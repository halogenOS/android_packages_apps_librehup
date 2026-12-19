// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.app.Activity
import android.content.Intent
import android.content.pm.ApplicationInfo
import android.hardware.usb.UsbManager
import android.os.Build
import android.os.Bundle

class MainActivity : Activity() {
    private val usbAccessories get() = (application as LibrehupApplication).usbAccessories

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val launchedFromHistory = (intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY) != 0
        if (savedInstanceState == null && !launchedFromHistory) {
            applySafeModeExtra(intent)
        }
        NativeEntry.permissionHostCreated(this)
        NativeEntry.launcherCreated()
        setContentView(DeviceSurface(this))
        if (savedInstanceState == null &&
            !launchedFromHistory &&
            intent.action == UsbManager.ACTION_USB_ACCESSORY_ATTACHED
        ) {
            usbAccessories.attached()
        }
    }

    override fun onStart() {
        super.onStart()
        NativeEntry.launcherStarted()
    }

    override fun onResume() {
        super.onResume()
        NativeEntry.launcherResumed()
    }

    override fun onUserInteraction() {
        super.onUserInteraction()
        AutoRelock.onUserInteraction()
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        applySafeModeExtra(intent)
        if (intent.action == UsbManager.ACTION_USB_ACCESSORY_ATTACHED) {
            usbAccessories.attached()
        }
    }

    private fun applySafeModeExtra(intent: Intent) {
        if (allowsSafeModeIntentExtra(intent) && intent.hasExtra(EXTRA_SAFE_MODE)) {
            runCatching {
                NativeEntry.setSafeMode(intent.getBooleanExtra(EXTRA_SAFE_MODE, false))
            }.onFailure { error ->
                warn("cannot apply safe_mode intent extra", error)
            }
        }
    }

    private fun allowsSafeModeIntentExtra(intent: Intent): Boolean {
        val appDebuggable = (applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE) != 0
        if (appDebuggable) {
            return true
        }
        if (Build.TYPE == "user") {
            return false
        }
        if (intent.hasExtra(Intent.EXTRA_REFERRER) || intent.hasExtra(Intent.EXTRA_REFERRER_NAME)) {
            return false
        }
        val caller = referrer
        return caller == null || (caller.scheme == "android-app" && caller.host == SHELL_PACKAGE)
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
        NativeEntry.permissionActivityDestroyed(this)
        NativeEntry.launcherDestroyed()
        super.onDestroy()
    }

    companion object {
        private const val EXTRA_SAFE_MODE = "safe_mode"
        private const val SHELL_PACKAGE = "com.android.shell"
    }
}
