// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.companion.virtual.VirtualDeviceManager.VirtualDevice
import android.content.res.Configuration
import java.lang.reflect.InvocationTargetException
import java.lang.reflect.Method
import java.util.concurrent.atomic.AtomicBoolean

internal object DisplayUiMode {
    private val unsupported = AtomicBoolean(false)

    private val setDisplayUiMode: Method? by lazy {
        try {
            VirtualDevice::class.java.getMethod(
                "setDisplayUiMode",
                Int::class.javaPrimitiveType,
                Int::class.javaPrimitiveType,
            )
        } catch (absent: NoSuchMethodException) {
            warn("VirtualDevice.setDisplayUiMode is unavailable on this platform", absent)
            null
        }
    }

    fun applyNightMode(device: VirtualDevice, displayId: Int, nightMode: Boolean) {
        if (unsupported.get()) {
            return
        }
        val method = setDisplayUiMode ?: return
        val uiMode = Configuration.UI_MODE_TYPE_UNDEFINED or
            if (nightMode) Configuration.UI_MODE_NIGHT_YES else Configuration.UI_MODE_NIGHT_NO
        try {
            method.invoke(device, displayId, uiMode)
        } catch (failure: InvocationTargetException) {
            val cause = failure.cause ?: failure
            if (cause is UnsupportedOperationException) {
                if (unsupported.compareAndSet(false, true)) {
                    warn("VirtualDevice.setDisplayUiMode is unsupported on this device", cause)
                }
                return
            }
            throw cause
        }
    }
}
