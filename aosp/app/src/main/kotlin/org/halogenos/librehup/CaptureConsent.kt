// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.app.Activity
import android.content.Intent
import android.media.projection.MediaProjectionManager
import android.net.Uri
import android.os.Bundle
import android.provider.Settings

class CaptureConsent : Activity() {
    init {
        System.loadLibrary("librehup")
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        NativeEntry.serviceHostCreated(applicationContext)
        NativeEntry.captureConsentOpened(this)
    }

    fun askProjection() = runOnUiThread {
        if (isFinishing || isDestroyed) {
            NativeEntry.captureConsentClosed(this)
            return@runOnUiThread
        }
        try {
            val consent = getSystemService(MediaProjectionManager::class.java).createScreenCaptureIntent()
            startActivityForResult(consent, PROJECTION_REQUEST)
        } catch (failure: Throwable) {
            NativeEntry.captureConsentFailed(failure)
        }
    }

    fun openAppSettings() = startActivity(
        Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", packageName, null))
    )

    fun close() = runOnUiThread(::finish)

    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        if (requestCode != PROJECTION_REQUEST) {
            return
        }
        if (resultCode == RESULT_OK && data != null) {
            NativeEntry.captureConsentGiven(resultCode, data)
        } else {
            NativeEntry.captureConsentDeclined()
        }
    }

    override fun onRequestPermissionsResult(
        requestCode: Int,
        permissions: Array<out String>,
        grantResults: IntArray,
    ) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        PermissionPrompt.answered(this, requestCode, permissions, grantResults)
    }

    override fun onDestroy() {
        NativeEntry.captureConsentClosed(this)
        NativeEntry.permissionActivityDestroyed(this)
        super.onDestroy()
    }

    private companion object {
        const val PROJECTION_REQUEST = 1
    }
}
