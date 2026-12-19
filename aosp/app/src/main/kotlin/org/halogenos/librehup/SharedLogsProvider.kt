// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.content.ContentProvider
import android.content.ContentResolver
import android.content.ContentValues
import android.content.Context
import android.database.Cursor
import android.database.MatrixCursor
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.provider.OpenableColumns
import java.io.File
import java.io.FileNotFoundException
import java.io.IOException
import java.nio.file.Files

class SharedLogsProvider : ContentProvider() {
    override fun onCreate(): Boolean = true

    override fun getType(uri: Uri): String? = if (resolveArchive(uri) != null) ZIP_MIME_TYPE else null

    override fun openFile(uri: Uri, mode: String): ParcelFileDescriptor {
        if (mode != "r") throw SecurityException("Shared logs are read-only")
        val file = resolveArchive(uri) ?: throw FileNotFoundException("Log archive not available")
        return ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_READ_ONLY)
    }

    override fun query(
        uri: Uri,
        projection: Array<out String>?,
        selection: String?,
        selectionArgs: Array<out String>?,
        sortOrder: String?,
    ): Cursor? {
        val file = resolveArchive(uri) ?: return null
        val requested = projection ?: arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE)
        val columns = mutableListOf<String>()
        val values = mutableListOf<Any>()
        for (column in requested) {
            when (column) {
                OpenableColumns.DISPLAY_NAME -> {
                    columns += OpenableColumns.DISPLAY_NAME
                    values += file.name
                }
                OpenableColumns.SIZE -> {
                    columns += OpenableColumns.SIZE
                    values += file.length()
                }
            }
        }
        return MatrixCursor(columns.toTypedArray(), 1).apply {
            addRow(values.toTypedArray())
        }
    }

    override fun insert(uri: Uri, values: ContentValues?): Uri? =
        throw UnsupportedOperationException("Shared logs are read-only")

    override fun update(
        uri: Uri,
        values: ContentValues?,
        selection: String?,
        selectionArgs: Array<out String>?,
    ): Int = throw UnsupportedOperationException("Shared logs are read-only")

    override fun delete(uri: Uri, selection: String?, selectionArgs: Array<out String>?): Int =
        throw UnsupportedOperationException("Shared logs are read-only")

    private fun resolveArchive(uri: Uri): File? {
        val appContext = context ?: return null
        if (uri.scheme != ContentResolver.SCHEME_CONTENT || uri.authority != authority(appContext)) return null
        val segments = uri.pathSegments
        if (segments.size != 1) return null
        val name = segments[0]
        if (!ARCHIVE_NAME.matches(name) || name.contains("..")) return null
        return try {
            val base = File(appContext.cacheDir, SHARED_LOGS_DIRECTORY).canonicalFile
            val candidate = File(base, name)
            if (Files.isSymbolicLink(candidate.toPath())) return null
            val target = candidate.canonicalFile
            target.takeIf { it.parentFile == base && it.isFile }
        } catch (failure: IOException) {
            null
        }
    }

    companion object {
        internal const val SHARED_LOGS_DIRECTORY = "shared-logs"
        internal const val ZIP_MIME_TYPE = "application/zip"
        private val ARCHIVE_NAME = Regex("^[A-Za-z0-9._-]+\\.zip$")

        internal fun authority(context: Context): String = "${context.packageName}.logs"

        internal fun uriFor(context: Context, archive: File): Uri =
            Uri.Builder()
                .scheme(ContentResolver.SCHEME_CONTENT)
                .authority(authority(context))
                .appendPath(archive.name)
                .build()
    }
}
