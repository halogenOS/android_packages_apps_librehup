// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.os.BatteryManager
import android.telephony.SignalStrength
import android.telephony.TelephonyCallback
import android.telephony.TelephonyDisplayInfo
import android.telephony.TelephonyManager

internal class DeviceStatus(context: Context) {
    private val context = context.applicationContext
    private val lock = Any()
    private var closed = false
    private var followedRadio: TelephonyManager? = null
    private var followsBattery = false

    private val telephonyChanged = object :
        TelephonyCallback(),
        TelephonyCallback.SignalStrengthsListener,
        TelephonyCallback.DisplayInfoListener {
        override fun onSignalStrengthsChanged(strength: SignalStrength) =
            NativeEntry.deviceSignalChanged(strength.level)

        override fun onDisplayInfoChanged(telephonyDisplayInfo: TelephonyDisplayInfo) =
            NativeEntry.deviceNetworkTypeChanged(
                telephonyDisplayInfo.networkType,
                telephonyDisplayInfo.overrideNetworkType,
            )
    }
    private val batteryChanged = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) = reportBattery(intent)
    }

    init {
        try {
            synchronized(lock) {
                radio()?.let { radio ->
                    radio.signalStrength?.let { NativeEntry.deviceSignalChanged(it.level) }
                    radio.registerTelephonyCallback(this.context.mainExecutor, telephonyChanged)
                    followedRadio = radio
                }
                val battery = this.context.registerReceiver(
                    batteryChanged,
                    IntentFilter(Intent.ACTION_BATTERY_CHANGED),
                    Context.RECEIVER_NOT_EXPORTED,
                )
                followsBattery = true
                battery?.let(::reportBattery)
            }
        } catch (failure: Throwable) {
            close()
            throw failure
        }
    }

    fun close() {
        synchronized(lock) {
            if (closed) return
            closed = true
            followedRadio?.unregisterTelephonyCallback(telephonyChanged)
            followedRadio = null
            if (followsBattery) context.unregisterReceiver(batteryChanged)
            followsBattery = false
        }
    }

    private fun radio(): TelephonyManager? =
        if (context.packageManager.hasSystemFeature(PackageManager.FEATURE_TELEPHONY_RADIO_ACCESS)) {
            context.getSystemService(TelephonyManager::class.java)
        } else {
            null
        }

    private fun reportBattery(intent: Intent) {
        if (!intent.hasExtra(BatteryManager.EXTRA_LEVEL) || !intent.hasExtra(BatteryManager.EXTRA_SCALE)) return
        NativeEntry.deviceBatteryChanged(
            intent.getIntExtra(BatteryManager.EXTRA_LEVEL, 0),
            intent.getIntExtra(BatteryManager.EXTRA_SCALE, 0),
            intent.getIntExtra(BatteryManager.EXTRA_PLUGGED, 0) != 0,
        )
    }
}
