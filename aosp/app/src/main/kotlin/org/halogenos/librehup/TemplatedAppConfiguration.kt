// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.content.Context
import android.content.res.Configuration

internal data class VehicleDisplay(val widthDp: Int, val heightDp: Int, val densityDpi: Int, val nightMode: Boolean) {
    init {
        require(widthDp > 0 && heightDp > 0 && densityDpi > 0) { "The vehicle display $this has no area or density" }
    }
}

internal class TemplatedAppConfiguration(private val context: Context) {
    private var display: VehicleDisplay? = null

    fun show(next: VehicleDisplay) {
        display = next
    }

    fun current(): Configuration =
        Configuration(context.resources.configuration).apply {
            val night = display?.let { shown ->
                screenWidthDp = shown.widthDp
                screenHeightDp = shown.heightDp
                smallestScreenWidthDp = minOf(shown.widthDp, shown.heightDp)
                densityDpi = shown.densityDpi
                if (shown.nightMode) Configuration.UI_MODE_NIGHT_YES else Configuration.UI_MODE_NIGHT_NO
            } ?: (uiMode and Configuration.UI_MODE_NIGHT_MASK)
            uiMode = Configuration.UI_MODE_TYPE_CAR or night
        }
}
