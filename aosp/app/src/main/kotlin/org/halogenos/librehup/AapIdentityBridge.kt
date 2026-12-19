// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.content.Context
import android.content.pm.PackageInfo
import android.content.pm.PackageManager
import java.io.File
import java.io.FilterInputStream
import java.io.IOException
import java.io.InputStream
import java.io.OutputStream
import java.net.HttpURLConnection
import java.net.URI
import java.net.URL
import java.security.MessageDigest
import java.util.HexFormat
import java.util.zip.GZIPInputStream
import javax.net.ssl.HttpsURLConnection

private const val GEARHEAD_PACKAGE = "com.google.android.projection.gearhead"

private const val REPOSITORY_HOST = "apps.grapheneos.org"

private const val CONNECT_TIMEOUT_MILLISECONDS = 15_000

private const val METADATA_READ_TIMEOUT_MILLISECONDS = 30_000

private const val APK_READ_TIMEOUT_MILLISECONDS = 60_000

private const val HTTPS_PORT = 443

private const val MIN_WHOLE_FILE_SIGNATURE_SCHEME = 2

private const val COPY_BLOCK_BYTES = 64 * 1024

private const val DOWNLOAD_FILE_NAME = "aap-identity-download.apk"

internal sealed class RepositoryException(message: String, cause: Throwable?) : IOException(message, cause)

internal class RepositoryUnreachableException(address: String, cause: IOException) :
    RepositoryException("cannot reach $address", cause)

internal class RepositoryStatusException(address: String, val status: Int) :
    RepositoryException("$address answered HTTP $status", null)

internal class ResponseTooLargeException(maxBytes: Long) :
    RepositoryException("the response exceeds $maxBytes bytes", null)

internal class DownloadFileException(message: String, cause: IOException?) : RepositoryException(message, cause)

internal object AapIdentityBridge {
    @JvmStatic
    fun installedGearheadSourcePath(context: Context, expectedSignerSha256Hex: String): String? {
        val info = try {
            context.packageManager.getPackageInfo(GEARHEAD_PACKAGE, signingCertificatesFlags())
        } catch (notInstalled: PackageManager.NameNotFoundException) {
            return null
        }
        return info.takeIf { it.hasOnlySigner(expectedSignerSha256Hex) }?.applicationInfo?.sourceDir
    }

    @JvmStatic
    fun verifyApkSigner(context: Context, apkPath: String, expectedSignerSha256Hex: String): Boolean {
        val info = context.packageManager.getPackageArchiveInfo(apkPath, signingCertificatesFlags())
            ?: return false
        return info.packageName == GEARHEAD_PACKAGE && info.hasOnlySigner(expectedSignerSha256Hex)
    }

    @JvmStatic
    fun fetchMetadata(urlString: String, maxBytes: Int): ByteArray =
        fromRepository(urlString) {
            openRepository(urlString, METADATA_READ_TIMEOUT_MILLISECONDS).use { response ->
                val body = java.io.ByteArrayOutputStream()
                response.stream.copyBounded(body, maxBytes.toLong())
                body.toByteArray()
            }
        }

    @JvmStatic
    fun downloadApkToTemp(
        context: Context,
        urlString: String,
        gzipped: Boolean,
        maxWireBytes: Long,
        maxOutputBytes: Long,
    ): String {
        val outFile = File(context.cacheDir, DOWNLOAD_FILE_NAME)
        if (outFile.exists() && !outFile.delete()) {
            throw DownloadFileException("cannot remove the earlier download at ${outFile.absolutePath}", null)
        }
        try {
            fromRepository(urlString) {
                openRepository(urlString, APK_READ_TIMEOUT_MILLISECONDS).use { response ->
                    val wire = BoundedInputStream(response.stream, maxWireBytes)
                    val body = if (gzipped) GZIPInputStream(wire) else wire
                    body.use { stream -> DownloadFileStream(outFile).use { stream.copyBounded(it, maxOutputBytes) } }
                }
            }
        } catch (failure: Throwable) {
            if (!outFile.delete() && outFile.exists()) {
                failure.addSuppressed(IOException("cannot remove the partial download at ${outFile.absolutePath}"))
            }
            throw failure
        }
        return outFile.absolutePath
    }

    private fun signingCertificatesFlags(): PackageManager.PackageInfoFlags =
        PackageManager.PackageInfoFlags.of(PackageManager.GET_SIGNING_CERTIFICATES.toLong())

    private fun PackageInfo.hasOnlySigner(expectedSha256Hex: String): Boolean {
        val signing = signingInfo ?: return false
        if (signing.schemeVersion < MIN_WHOLE_FILE_SIGNATURE_SCHEME || signing.hasMultipleSigners()) return false
        val signer = signing.apkContentsSigners?.singleOrNull() ?: return false
        val digest = MessageDigest.getInstance("SHA-256").digest(signer.toByteArray())
        return HexFormat.of().formatHex(digest).equals(expectedSha256Hex, ignoreCase = true)
    }

    private inline fun <T> fromRepository(urlString: String, request: () -> T): T =
        try {
            request()
        } catch (sorted: RepositoryException) {
            throw sorted
        } catch (failure: IOException) {
            throw RepositoryUnreachableException(urlString, failure)
        }

    private fun openRepository(urlString: String, readTimeoutMilliseconds: Int): RepositoryResponse {
        val url = URI(urlString).toURL()
        require(url.isRepositoryAddress()) { "refusing to fetch $urlString outside https://$REPOSITORY_HOST" }
        val connection = url.openConnection() as HttpsURLConnection
        try {
            connection.instanceFollowRedirects = false
            connection.connectTimeout = CONNECT_TIMEOUT_MILLISECONDS
            connection.readTimeout = readTimeoutMilliseconds
            val status = connection.responseCode
            if (status < 0) {
                throw IOException("$urlString answered without a valid HTTP status line")
            }
            if (status != HttpURLConnection.HTTP_OK) {
                throw RepositoryStatusException(urlString, status)
            }
            return RepositoryResponse(connection, connection.inputStream)
        } catch (failure: Throwable) {
            connection.disconnect()
            throw failure
        }
    }

    private fun URL.isRepositoryAddress(): Boolean =
        protocol == "https" && host == REPOSITORY_HOST && (port == -1 || port == HTTPS_PORT) && userInfo == null

    private class RepositoryResponse(
        private val connection: HttpsURLConnection,
        val stream: InputStream,
    ) : AutoCloseable {
        override fun close() {
            try {
                stream.close()
            } finally {
                connection.disconnect()
            }
        }
    }

    private class DownloadFileStream(private val file: File) : OutputStream() {
        private val stream = writing { file.outputStream() }

        override fun write(byte: Int) = writing { stream.write(byte) }

        override fun write(buffer: ByteArray, offset: Int, length: Int) =
            writing { stream.write(buffer, offset, length) }

        override fun close() = writing { stream.close() }

        private inline fun <T> writing(write: () -> T): T =
            try {
                write()
            } catch (failure: IOException) {
                throw DownloadFileException("cannot write the download at ${file.absolutePath}", failure)
            }
    }

    private class BoundedInputStream(delegate: InputStream, private val maxBytes: Long) : FilterInputStream(delegate) {
        private var count = 0L

        override fun read(): Int = super.read().also { if (it >= 0) counted(1) }

        override fun read(buffer: ByteArray, offset: Int, length: Int): Int =
            super.read(buffer, offset, length).also { if (it > 0) counted(it.toLong()) }

        override fun skip(n: Long): Long = super.skip(n).also(::counted)

        override fun markSupported(): Boolean = false

        private fun counted(bytes: Long) {
            count += bytes
            if (count > maxBytes) {
                throw ResponseTooLargeException(maxBytes)
            }
        }
    }

    private fun InputStream.copyBounded(target: OutputStream, maxBytes: Long) {
        val block = ByteArray(COPY_BLOCK_BYTES)
        var written = 0L
        while (true) {
            val count = read(block)
            if (count < 0) return
            written += count
            if (written > maxBytes) {
                throw ResponseTooLargeException(maxBytes)
            }
            target.write(block, 0, count)
        }
    }
}
