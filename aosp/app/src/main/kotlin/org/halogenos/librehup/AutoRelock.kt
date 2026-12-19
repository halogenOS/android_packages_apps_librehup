// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.app.admin.DevicePolicyManager
import android.content.Context
import android.hardware.Sensor
import android.hardware.SensorEvent
import android.hardware.SensorEventListener
import android.hardware.SensorManager
import android.os.Handler
import android.os.Looper
import android.os.PowerManager
import android.os.SystemClock

internal object AutoRelock {
    private const val HANDHELD_MOTION_THRESHOLD_MPS2 = 0.35f
    private const val HANDHELD_MOTION_THRESHOLD_SQUARED =
        HANDHELD_MOTION_THRESHOLD_MPS2 * HANDHELD_MOTION_THRESHOLD_MPS2

    private const val STILLNESS_DURATION_MS = 5_000L

    private val mainHandler = Handler(Looper.getMainLooper())

    private var armed = false
    private var listening = false
    private var sensorManager: SensorManager? = null
    private var appContext: Context? = null
    private var hasBaseline = false
    private var baselineX = 0f
    private var baselineY = 0f
    private var baselineZ = 0f
    private var stillSinceMs = 0L

    private val listener = object : SensorEventListener {
        override fun onSensorChanged(event: SensorEvent) {
            handleSample(event)
        }

        override fun onAccuracyChanged(sensor: Sensor?, accuracy: Int) {}
    }

    @JvmStatic
    fun setRelockArmed(context: Context, armed: Boolean) {
        val applicationContext = context.applicationContext
        runOnMain {
            this.appContext = applicationContext
            this.armed = armed
            syncMonitoring(applicationContext)
        }
    }

    fun onScreenOff() {
        runOnMain {
            stopListening()
        }
    }

    fun sync(context: Context) {
        val applicationContext = context.applicationContext
        runOnMain {
            this.appContext = applicationContext
            syncMonitoring(applicationContext)
        }
    }

    fun onUserInteraction() {
        runOnMain {
            if (armed && listening) {
                resetStillness()
            }
        }
    }

    private fun runOnMain(action: () -> Unit) {
        if (Looper.myLooper() === Looper.getMainLooper()) {
            action()
        } else {
            mainHandler.post(action)
        }
    }

    private fun syncMonitoring(context: Context) {
        if (shouldMonitor(context)) {
            startListening(context)
        } else {
            stopListening()
        }
    }

    private fun shouldMonitor(context: Context): Boolean =
        armed && isInteractive(context) && !DeviceLockMonitor.isDeviceLocked(context)

    private fun isInteractive(context: Context): Boolean =
        context.getSystemService(PowerManager::class.java)?.isInteractive == true

    private fun startListening(context: Context) {
        if (listening) return
        val manager = context.getSystemService(SensorManager::class.java)
        if (manager == null) {
            warn("cannot monitor phone stillness because SensorManager is unavailable")
            return
        }
        val accelerometer = manager.getDefaultSensor(Sensor.TYPE_ACCELEROMETER)
        if (accelerometer == null) {
            warn("cannot monitor phone stillness because no accelerometer is available")
            return
        }
        resetStillness()
        if (manager.registerListener(
                listener,
                accelerometer,
                SensorManager.SENSOR_DELAY_NORMAL,
                mainHandler,
            )
        ) {
            sensorManager = manager
            listening = true
        } else {
            warn("cannot register accelerometer listener for automatic re-lock")
        }
    }

    private fun stopListening() {
        if (listening) {
            sensorManager?.unregisterListener(listener)
            listening = false
        }
        resetStillness()
    }

    private fun resetStillness() {
        hasBaseline = false
        stillSinceMs = 0L
    }

    private fun handleSample(event: SensorEvent) {
        val context = appContext
        if (context == null || !shouldMonitor(context)) {
            stopListening()
            return
        }
        val values = event.values
        if (values.size < 3) return
        val nowMs = SystemClock.elapsedRealtime()
        val x = values[0]
        val y = values[1]
        val z = values[2]
        if (!hasBaseline) {
            baselineX = x
            baselineY = y
            baselineZ = z
            hasBaseline = true
            stillSinceMs = nowMs
            return
        }
        val dx = x - baselineX
        val dy = y - baselineY
        val dz = z - baselineZ
        if (dx * dx + dy * dy + dz * dz > HANDHELD_MOTION_THRESHOLD_SQUARED) {
            baselineX = x
            baselineY = y
            baselineZ = z
            stillSinceMs = nowMs
            return
        }
        if (nowMs - stillSinceMs >= STILLNESS_DURATION_MS) {
            stopListening()
            lockDeviceNow(context)
        }
    }

    private fun lockDeviceNow(context: Context) {
        val policy = context.getSystemService(DevicePolicyManager::class.java)
        if (policy == null) {
            warn("cannot lock device automatically because DevicePolicyManager is unavailable")
            return
        }
        try {
            policy.lockNow()
        } catch (failure: SecurityException) {
            warn("cannot lock device automatically without LOCK_DEVICE permission", failure)
        } catch (failure: IllegalStateException) {
            warn("cannot lock device automatically in current device state", failure)
        }
    }
}
