// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.view.MotionEvent
import android.view.Surface
import org.halogenos.librehup.projected.contract.TextEditParcel
import org.halogenos.librehup.projected.contract.WindowRoleCode
import org.halogenos.librehup.projected.contract.WindowValuesParcel

internal class HostedAppsWindows(private val apps: HostedApps) {
    fun openHome(binding: Long, window: Int, surface: Surface, values: WindowValuesParcel) =
        open(binding, window, WindowRoleCode.HOME, null, surface, values)

    fun openCard(binding: Long, window: Int, name: String, surface: Surface, values: WindowValuesParcel) =
        open(binding, window, WindowRoleCode.CARD, name, surface, values)

    fun openPage(binding: Long, window: Int, name: String?, surface: Surface, values: WindowValuesParcel) =
        open(binding, window, WindowRoleCode.APP, name, surface, values)

    private fun open(
        binding: Long,
        window: Int,
        role: Byte,
        name: String?,
        surface: Surface,
        values: WindowValuesParcel,
    ) {
        apps.onApp(BindingId(binding)) { app, _ ->
            surface.releasedAfter { app.openWindow(window, role, name, surface, values) }
        }
    }

    fun resizeWindow(binding: Long, window: Int, surface: Surface, values: WindowValuesParcel) {
        apps.onApp(BindingId(binding)) { app, _ ->
            surface.releasedAfter { app.resizeWindow(window, surface, values) }
        }
    }

    fun updateWindow(binding: Long, window: Int, values: WindowValuesParcel) {
        apps.onApp(BindingId(binding)) { app, _ -> app.updateWindow(window, values) }
    }

    fun showWindow(binding: Long, window: Int) {
        apps.onApp(BindingId(binding)) { app, _ -> app.showWindow(window) }
    }

    fun stopWindow(binding: Long, window: Int) {
        apps.onApp(BindingId(binding)) { app, _ -> app.stopWindow(window) }
    }

    fun closeWindow(binding: Long, window: Int) {
        apps.onApp(BindingId(binding)) { app, _ -> app.closeWindow(window) }
    }

    fun touch(binding: Long, window: Int, event: MotionEvent) {
        apps.onApp(BindingId(binding)) { app, _ -> app.touch(window, event) }
    }

    fun editText(binding: Long, window: Int, session: Long, edit: TextEditParcel) {
        apps.onApp(BindingId(binding)) { app, _ -> app.editText(window, session, edit) }
    }

    fun back(binding: Long, window: Int) {
        apps.onApp(BindingId(binding)) { app, _ -> NativeEntry.hostedAppBack(binding, window, app.back(window)) }
    }
}

private inline fun Surface.releasedAfter(call: () -> Unit) {
    try {
        call()
    } finally {
        release()
    }
}
