// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.util.Log
import java.io.File
import java.io.FileNotFoundException
import java.io.FileOutputStream
import java.io.IOException
import java.io.RandomAccessFile
import java.nio.file.Files
import java.nio.file.NoSuchFileException
import java.nio.file.StandardCopyOption
import java.nio.file.attribute.BasicFileAttributes
import java.text.ParsePosition
import java.time.OffsetDateTime
import java.time.ZoneOffset
import java.time.ZonedDateTime
import java.time.format.DateTimeFormatter
import java.time.format.DateTimeParseException
import java.util.Locale
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream
import kotlin.concurrent.thread

internal class SavedLogs(
    filesDirectory: File,
    private val dumpNativeThreads: () -> String = NativeEntry::dumpProcessThreads,
) {
    private val directory = File(filesDirectory, "logs")
    private val log = RotatedFile(directory, "app.log")
    private val current = log.current
    private val tailRecovered = CountDownLatch(1)

    fun startCapture() {
        thread(isDaemon = true, name = "Saved logs") {
            try {
                recoverTail()
            } catch (failure: IOException) {
                Log.e("librehup", "Recovering saved logs failed", failure)
            } finally {
                tailRecovered.countDown()
            }
            try {
                capture()
            } catch (failure: IOException) {
                Log.e("librehup", "Capturing saved logs failed", failure)
            }
        }
    }

    private fun capture(): Nothing {
        Files.createDirectories(directory.toPath())
        val logcat = logcat(
            "-r",
            "${RotatedFile.MAXIMUM_KIBIBYTES}",
            "-n",
            "${RotatedFile.COPIES}",
            "-f",
            current.path,
        )
        try {
            val output = logcat.inputStream.bufferedReader().use { it.readText() }
            val status = logcat.waitFor()
            throw IOException("logcat exited with status $status: $output")
        } finally {
            if (logcat.isAlive) logcat.destroy()
        }
    }

    private fun recoverTail() {
        if (!current.isFile) return
        val lines = completeLines(Files.readAllBytes(current.toPath())).dropLastWhile { stampOf(it.text) == null }
        val end = lines.lastOrNull()?.end ?: 0L
        if (current.length() != end) {
            RandomAccessFile(current, "rw").use { it.setLength(end) }
        }
        val saved = savedEnd(lines.asReversed().asSequence().map { it.text }) ?: return
        val replayed = completeLines(replaySince(epochSeconds(saved.stamp))).map { it.text }
        val missing = saved.after(replayed.filter { stampOf(it) == saved.stamp }) ?: return
        if (missing.isEmpty()) return
        FileOutputStream(current, true).use { output -> output.write(utf8Lines(missing)) }
    }

    private fun replaySince(since: String?): ByteArray {
        val logcat = logcat("-d", *since?.let { arrayOf("-T", it) }.orEmpty())
        try {
            val output = logcat.inputStream.use { it.readBytes() }
            val status = logcat.waitFor()
            if (status != 0) throw IOException("logcat exited with status $status: ${output.decodeToString()}")
            return output
        } finally {
            if (logcat.isAlive) logcat.destroy()
        }
    }

    private fun logcat(vararg options: String): Process =
        ProcessBuilder(listOf("logcat", "-b", "main,system,crash", "-v", "threadtime,year,usec,zone") + options)
            .apply { environment()["TZ"] = "UTC" }
            .redirectErrorStream(true)
            .start()

    fun archive(directory: File, version: String, now: ZonedDateTime): File {
        val threads = captureThreads(now)
        tailRecovered.await()
        Files.createDirectories(directory.toPath())
        val safeVersion = sanitizeVersion(version)
        val destination = File(directory, "librehup-logs-$safeVersion-${now.format(ARCHIVE_STAMP)}.zip")
        val partial = File.createTempFile(destination.name, ".partial", destination.absoluteFile.parentFile)
        try {
            packConsistently(partial, threads)
            FileOutputStream(partial, true).use { it.fd.sync() }
            Files.move(
                partial.toPath(),
                destination.toPath(),
                StandardCopyOption.ATOMIC_MOVE,
                StandardCopyOption.REPLACE_EXISTING,
            )
        } finally {
            partial.delete()
        }
        return destination
    }

    private fun packConsistently(zip: File, threads: ByteArray) {
        repeat(PACK_ATTEMPTS) {
            val identities = identities()
            pack(zip, threads)
            if (identities() == identities) return
        }
        throw IOException("The saved logs rotated during each of $PACK_ATTEMPTS reads")
    }

    private fun pack(zip: File, threads: ByteArray) {
        val files = log.oldestFirst.filter(File::isFile)
        ZipOutputStream(zip.outputStream().buffered()).use { output ->
            val copied = mutableListOf<Pair<File, Long>>()
            for (file in files) {
                val input = try {
                    file.inputStream()
                } catch (rotated: FileNotFoundException) {
                    continue
                }
                val length = input.use { stream ->
                    output.putNextEntry(ZipEntry(file.name))
                    val written = stream.copyTo(output)
                    output.closeEntry()
                    written
                }
                copied += file to length
            }
            val tailBytes = tail(copied)
            if (copied.isEmpty() && tailBytes.isEmpty()) throw IOException("No saved logs")
            output.putNextEntry(ZipEntry("${current.name}.tail"))
            output.write(tailBytes)
            output.closeEntry()
            output.putNextEntry(ZipEntry(THREADS_ENTRY))
            output.write(threads)
            output.closeEntry()
        }
    }

    private fun captureThreads(now: ZonedDateTime): ByteArray {
        val report = StringBuilder()
        val utcStamp = now.withZoneSameInstant(ZoneOffset.UTC).format(DateTimeFormatter.ISO_OFFSET_DATE_TIME)
        report.append("=== Process threads ===\n")
        report.append("timestamp_utc: ").append(utcStamp).append('\n')
        report.append("pid: ").append(android.os.Process.myPid()).append("\n\n")
        report.append("=== Native threads ===\n")
        val nativeDump = try {
            dumpNativeThreads()
        } catch (failure: Throwable) {
            "Native thread dump failed: ${failure::class.java.simpleName}: ${failure.message}\n"
        }
        report.append(nativeDump)
        if (!nativeDump.endsWith('\n')) {
            report.append('\n')
        }
        report.append("\n=== Managed threads ===\n")
        val managedThreads = Thread.getAllStackTraces().entries.sortedBy { (thread, _) -> thread.threadId() }
        for ((thread, frames) in managedThreads) {
            report.append('"').append(thread.name).append('"')
                .append(" id=").append(thread.threadId())
                .append(if (thread.isDaemon) " daemon" else "")
                .append(" state=").append(thread.state)
                .append('\n')
            for (frame in frames) {
                report.append("    at ").append(frame).append('\n')
            }
        }
        return report.toString().toByteArray(Charsets.UTF_8)
    }

    private fun tail(copied: List<Pair<File, Long>>): ByteArray {
        val saved = copied.asReversed().firstNotNullOfOrNull { (file, length) -> savedEnd(file, length) }
        val replayed = try {
            completeLines(replaySince(saved?.let { epochSeconds(it.stamp) })).map { it.text }
        } catch (failure: IOException) {
            return utf8Lines(listOf("Replaying the end of the log failed: ${failure.message}"))
        }
        return utf8Lines(saved?.after(replayed.dropWhile { stampOf(it) == null }) ?: replayed)
    }

    private fun identities(): List<Any?> = log.oldestFirst.map { file ->
        try {
            Files.readAttributes(file.toPath(), BasicFileAttributes::class.java).fileKey()
        } catch (missing: NoSuchFileException) {
            null
        }
    }

    private class SavedLine(val text: String, val end: Long)

    private class SavedEnd(val stamp: String, val lines: List<String>) {
        fun after(replayed: List<String>): List<String>? =
            replayed.drop(lines.size).takeIf { replayed.take(lines.size) == lines }
    }

    private companion object {
        val STAMP: DateTimeFormatter = DateTimeFormatter.ofPattern("uuuu-MM-dd HH:mm:ss.SSSSSS xx", Locale.ROOT)
        val ARCHIVE_STAMP: DateTimeFormatter = DateTimeFormatter.ofPattern("uuuu-MM-dd-HHmmss", Locale.ROOT)
        val DISALLOWED_VERSION_CHARS = Regex("[^A-Za-z0-9._-]")
        val REPEATED_DOTS = Regex("\\.{2,}")
        const val PACK_ATTEMPTS = 3
        const val THREADS_ENTRY = "threads.txt"

        val NEWLINE = '\n'.code.toByte()

        fun sanitizeVersion(version: String): String =
            version
                .replace(DISALLOWED_VERSION_CHARS, "_")
                .replace(REPEATED_DOTS, "_")
                .ifEmpty { "unknown" }

        fun completeLines(bytes: ByteArray): List<SavedLine> {
            var start = 0
            return bytes.indices.filter { bytes[it] == NEWLINE }.map { newline ->
                SavedLine(String(bytes, start, newline - start, Charsets.UTF_8), newline + 1L)
                    .also { start = newline + 1 }
            }
        }

        fun completeLinesNewestFirst(file: RandomAccessFile, length: Long): Sequence<String> = sequence {
            val block = ByteArray(DEFAULT_BUFFER_SIZE)
            var position = minOf(length, file.length())
            var following = ByteArray(0)
            var terminated = false
            while (position > 0) {
                val size = minOf(block.size.toLong(), position).toInt()
                position -= size
                file.seek(position)
                file.readFully(block, 0, size)
                var end = size
                for (index in size - 1 downTo 0) {
                    if (block[index] != NEWLINE) continue
                    if (terminated) yield(String(block.copyOfRange(index + 1, end) + following, Charsets.UTF_8))
                    terminated = true
                    following = ByteArray(0)
                    end = index
                }
                following = block.copyOfRange(0, end) + following
            }
            if (terminated) yield(String(following, Charsets.UTF_8))
        }

        fun savedEnd(file: File, length: Long): SavedEnd? =
            try {
                RandomAccessFile(file, "r").use { savedEnd(completeLinesNewestFirst(it, length)) }
            } catch (rotated: FileNotFoundException) {
                null
            }

        fun savedEnd(newestFirst: Sequence<String>): SavedEnd? {
            val stamped = newestFirst.dropWhile { stampOf(it) == null }
            val stamp = stamped.firstOrNull()?.let(::stampOf) ?: return null
            return SavedEnd(stamp, stamped.takeWhile { stampOf(it) == stamp }.toList().asReversed())
        }

        fun utf8Lines(lines: List<String>): ByteArray = lines.joinToString("") { "$it\n" }.toByteArray(Charsets.UTF_8)

        fun stampOf(line: String): String? {
            val position = ParsePosition(0)
            try {
                STAMP.parse(line, position)
            } catch (malformed: DateTimeParseException) {
                return null
            }
            return line.substring(0, position.index).takeIf { line.getOrNull(position.index) == ' ' }
        }

        fun epochSeconds(stamp: String): String {
            val instant = OffsetDateTime.parse(stamp, STAMP).toInstant()
            return String.format(
                Locale.ROOT,
                "%d.%06d",
                instant.epochSecond,
                TimeUnit.NANOSECONDS.toMicros(instant.nano.toLong()),
            )
        }
    }
}
