// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.content.ClipData
import android.content.Context
import android.content.Intent
import android.os.Handler
import android.os.Looper
import android.util.Log
import android.widget.Toast
import java.io.File
import java.time.ZonedDateTime
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.concurrent.thread

internal object SavedLogsSharing {
    private val sharing = AtomicBoolean(false)
    private val mainHandler = Handler(Looper.getMainLooper())

    @JvmStatic
    fun share(context: Context) {
        val appContext = context.applicationContext
        if (!sharing.compareAndSet(false, true)) return
        try {
            thread(isDaemon = true, name = "Share saved logs") {
                try {
                    val directory = File(appContext.cacheDir, SharedLogsProvider.SHARED_LOGS_DIRECTORY)
                    val archive = (appContext as LibrehupApplication).savedLogs
                        .archive(directory, readAppVersion(appContext), ZonedDateTime.now())
                    val uri = SharedLogsProvider.uriFor(appContext, archive)
                    val send = Intent(Intent.ACTION_SEND)
                        .setType(SharedLogsProvider.ZIP_MIME_TYPE)
                        .putExtra(Intent.EXTRA_STREAM, uri)
                        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                        .apply { clipData = ClipData.newRawUri(null, uri) }
                    val chooser = Intent.createChooser(send, null)
                        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                    mainHandler.post {
                        try {
                            appContext.startActivity(chooser)
                        } catch (failure: RuntimeException) {
                            Log.e("librehup", "Opening the share sheet for saved logs failed", failure)
                            showFailureToast(appContext)
                        }
                    }
                } catch (failure: Exception) {
                    Log.e("librehup", "Sharing saved logs failed", failure)
                    showFailure(appContext)
                } finally {
                    sharing.set(false)
                }
            }
        } catch (failure: Throwable) {
            sharing.set(false)
            throw failure
        }
    }

    private fun showFailure(context: Context) {
        mainHandler.post { showFailureToast(context) }
    }

    private fun showFailureToast(context: Context) {
        Toast.makeText(context, R.string.diagnostics_share_failed, Toast.LENGTH_LONG).show()
    }
}
