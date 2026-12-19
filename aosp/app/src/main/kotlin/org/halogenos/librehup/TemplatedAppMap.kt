// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.graphics.Rect
import android.os.DeadObjectException
import android.view.Surface

internal class TemplatedAppMap(private val calls: TemplatedAppCalls) {
    private var callback: SurfaceCallbackProxy? = null
    private var shown: MapSurface? = null
    private var area: Rect? = null

    fun setCallback(next: SurfaceCallbackProxy?) {
        val earlier = callback
        callback = next
        shown?.let { surface -> earlier?.let { tellDestroyed(it, surface, calls.replied("onSurfaceDestroyed")) } }
        if (next == null) {
            if (earlier != null) NativeEntry.templatedAppMapDropped(calls.token.host.id, calls.token.value)
        } else {
            if (earlier == null) NativeEntry.templatedAppMapWanted(calls.token.host.id, calls.token.value)
            shown?.let { offer(next, it) }
        }
    }

    fun show(surface: Surface, width: Int, height: Int, dpi: Int) {
        hide()
        val container = MapSurface(surface, width, height, dpi)
        shown = container
        callback?.let { offer(it, container) }
    }

    fun hide() {
        val container = shown ?: return
        shown = null
        try {
            callback?.let { tellDestroyed(it, container, calls.ignored) }
        } finally {
            container.surface.release()
        }
    }

    fun close() {
        hide()
    }

    fun forget() {
        callback = null
    }

    fun changeArea(visible: Rect) {
        area = visible
        callback?.let { tellArea(it, visible) }
    }

    fun scroll(distanceX: Double, distanceY: Double) = callback?.scroll(distanceX.toFloat(), distanceY.toFloat())

    fun fling(velocityX: Double, velocityY: Double) = callback?.fling(velocityX.toFloat(), velocityY.toFloat())

    fun scale(focusX: Double, focusY: Double, factor: Double) =
        callback?.scale(focusX.toFloat(), focusY.toFloat(), factor.toFloat())

    fun click(x: Double, y: Double) = callback?.click(x.toFloat(), y.toFloat())

    private fun offer(to: SurfaceCallbackProxy, surface: MapSurface) {
        to.offer(surface, calls.replied("onSurfaceAvailable"))
        area?.let { tellArea(to, it) }
    }

    private fun tellDestroyed(
        to: SurfaceCallbackProxy,
        container: MapSurface,
        replied: TemplatedAppReply,
    ) {
        try {
            to.destroy(container, replied)
        } catch (failure: Exception) {
            if (failure !is DeadObjectException) report(failure)
        }
    }

    private fun report(failure: Exception) =
        NativeEntry.templatedAppCallFailed(calls.token.host.id, calls.token.value, failure)

    private fun tellArea(to: SurfaceCallbackProxy, visible: Rect) {
        to.changeVisibleArea(visible, calls.replied("onVisibleAreaChanged"))
        to.changeStableArea(visible, calls.replied("onStableAreaChanged"))
    }
}
