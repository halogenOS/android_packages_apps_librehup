// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.app.Application
import android.content.Context
import android.util.Log

class LibrehupApplication : Application() {
    internal lateinit var savedLogs: SavedLogs
        private set
    internal lateinit var usbAccessories: UsbAccessories
        private set

    override fun onCreate() {
        super.onCreate()
        Log.i("librehup", "Build ${readAppVersion(this)}")
        savedLogs = SavedLogs(filesDir).also(SavedLogs::startCapture)
        System.loadLibrary("librehup")
        startHost("the service host", NativeEntry::serviceHostCreated)
        startHost("the wireless host", NativeEntry::wirelessHostCreated)
        DeviceLockMonitor.start(this)
        usbAccessories = UsbAccessories(this)
        VehicleSightings.followWhileRunning(this)
    }

    private inline fun startHost(host: String, created: (Context) -> Unit) {
        try {
            created(this)
        } catch (failure: RuntimeException) {
            Log.e(LibrehupApplication::class.java.simpleName, "$host did not start", failure)
        }
    }
}
