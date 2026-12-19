// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

internal object TemplatedAppProtocol {
    const val SERVICE_ACTION = "androidx.car.app.CarAppService"
    const val NAVIGATE_ACTION = "androidx.car.app.action.NAVIGATE"
    const val START_CAR_APP_BINDER_EXTRA = "androidx.car.app.extra.START_CAR_APP_BINDER_KEY"

    val hostApiLevels = 1..8
}

internal enum class TemplatedHostService(val wire: String) {
    App("app"),
    Navigation("navigation"),
    Constraints("constraints"),
    Suggestion("suggestion"),
    Hardware("hardware"),
    ;

    companion object {
        fun of(wire: String): TemplatedHostService? = entries.firstOrNull { it.wire == wire }
    }
}
