// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.app.KeyguardManager
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter

internal object DeviceLockMonitor {
    fun start(context: Context) {
        val appContext = context.applicationContext
        val receiver = object : BroadcastReceiver() {
            override fun onReceive(context: Context, intent: Intent) {
                report(appContext)
                if (intent.action == Intent.ACTION_SCREEN_OFF) {
                    AutoRelock.onScreenOff()
                } else {
                    AutoRelock.sync(appContext)
                }
            }
        }
        val filter = IntentFilter().apply {
            addAction(Intent.ACTION_USER_PRESENT)
            addAction(Intent.ACTION_SCREEN_OFF)
            addAction(Intent.ACTION_SCREEN_ON)
            addAction(Intent.ACTION_USER_UNLOCKED)
        }
        appContext.registerReceiver(receiver, filter, Context.RECEIVER_NOT_EXPORTED)
        report(appContext)
    }

    @JvmStatic
    fun isDeviceLocked(context: Context): Boolean =
        context.getSystemService(KeyguardManager::class.java)?.isDeviceLocked ?: true

    private fun report(context: Context) {
        try {
            NativeEntry.deviceLockStateChanged(isDeviceLocked(context))
        } catch (failure: RuntimeException) {
            warn("the native side did not take the device lock state", failure)
        }
    }
}
