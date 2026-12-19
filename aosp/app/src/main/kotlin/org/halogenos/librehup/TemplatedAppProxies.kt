// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.content.Intent
import android.content.res.Configuration
import android.graphics.Rect
import android.os.IBinder

private enum class TemplatedAppMethodOfApp(override val id: Int) : TemplatedAppMethod {
    Create(1),
    Start(2),
    Resume(3),
    Pause(4),
    Stop(5),
    NewIntent(6),
    ConfigurationChanged(7),
    GetManager(8),
    GetAppInfo(9),
    HandshakeCompleted(10),
}

internal class TemplatedAppProxy(binder: IBinder) {
    private val remote = TemplatedAppRemote(binder, TemplatedAppInterface.CarApp)

    fun create(host: IBinder, intent: Intent, configuration: Configuration, reply: TemplatedAppReply) =
        remote.call(TemplatedAppMethodOfApp.Create) {
            writeStrongBinder(host)
            writeTypedObject(intent, 0)
            writeTypedObject(configuration, 0)
            writeReply(reply)
        }

    fun start(reply: TemplatedAppReply) = remote.call(TemplatedAppMethodOfApp.Start) { writeReply(reply) }

    fun resume(reply: TemplatedAppReply) = remote.call(TemplatedAppMethodOfApp.Resume) { writeReply(reply) }

    fun pause(reply: TemplatedAppReply) = remote.call(TemplatedAppMethodOfApp.Pause) { writeReply(reply) }

    fun stop(reply: TemplatedAppReply) = remote.call(TemplatedAppMethodOfApp.Stop) { writeReply(reply) }

    fun deliver(intent: Intent, reply: TemplatedAppReply) =
        remote.call(TemplatedAppMethodOfApp.NewIntent) {
            writeTypedObject(intent, 0)
            writeReply(reply)
        }

    fun changeConfiguration(configuration: Configuration, reply: TemplatedAppReply) =
        remote.call(TemplatedAppMethodOfApp.ConfigurationChanged) {
            writeTypedObject(configuration, 0)
            writeReply(reply)
        }

    fun askManager(service: TemplatedHostService, reply: TemplatedAppReply) =
        remote.call(TemplatedAppMethodOfApp.GetManager) {
            writeString(service.wire)
            writeReply(reply)
        }

    fun askAppInfo(reply: TemplatedAppReply) = remote.call(TemplatedAppMethodOfApp.GetAppInfo) { writeReply(reply) }

    fun completeHandshake(handshake: HandshakeInfo, reply: TemplatedAppReply) =
        remote.call(TemplatedAppMethodOfApp.HandshakeCompleted) {
            writeBundled(handshake.encoded())
            writeReply(reply)
        }
}

private enum class AppManagerMethod(override val id: Int) : TemplatedAppMethod {
    GetTemplate(1),
    BackPressed(2),
}

internal class AppManagerProxy(binder: IBinder) {
    private val remote = TemplatedAppRemote(binder, TemplatedAppInterface.AppManager)

    fun askTemplate(reply: TemplatedAppReply) = remote.call(AppManagerMethod.GetTemplate) { writeReply(reply) }

    fun pressBack(reply: TemplatedAppReply) = remote.call(AppManagerMethod.BackPressed) { writeReply(reply) }
}

private enum class NavigationManagerMethod(override val id: Int) : TemplatedAppMethod {
    StopNavigation(1),
}

internal class NavigationManagerProxy(binder: IBinder) {
    private val remote = TemplatedAppRemote(binder, TemplatedAppInterface.NavigationManager)

    fun stopNavigation(reply: TemplatedAppReply) =
        remote.call(NavigationManagerMethod.StopNavigation) { writeReply(reply) }
}

private enum class SurfaceMethod(override val id: Int) : TemplatedAppMethod {
    SurfaceAvailable(1),
    VisibleAreaChanged(2),
    StableAreaChanged(3),
    SurfaceDestroyed(4),
    Scroll(5),
    Fling(6),
    Scale(7),
    Click(8),
}

internal class SurfaceCallbackProxy(binder: IBinder) {
    private val remote = TemplatedAppRemote(binder, TemplatedAppInterface.SurfaceCallback)

    fun offer(surface: MapSurface, reply: TemplatedAppReply) =
        remote.call(SurfaceMethod.SurfaceAvailable) {
            writeBundled(surface.encoded())
            writeReply(reply)
        }

    fun destroy(surface: MapSurface, reply: TemplatedAppReply) =
        remote.call(SurfaceMethod.SurfaceDestroyed) {
            writeBundled(surface.encoded())
            writeReply(reply)
        }

    fun changeVisibleArea(area: Rect, reply: TemplatedAppReply) =
        remote.call(SurfaceMethod.VisibleAreaChanged) {
            writeTypedObject(area, 0)
            writeReply(reply)
        }

    fun changeStableArea(area: Rect, reply: TemplatedAppReply) =
        remote.call(SurfaceMethod.StableAreaChanged) {
            writeTypedObject(area, 0)
            writeReply(reply)
        }

    fun scroll(distanceX: Float, distanceY: Float) =
        remote.call(SurfaceMethod.Scroll) {
            writeFloat(distanceX)
            writeFloat(distanceY)
        }

    fun fling(velocityX: Float, velocityY: Float) =
        remote.call(SurfaceMethod.Fling) {
            writeFloat(velocityX)
            writeFloat(velocityY)
        }

    fun scale(focusX: Float, focusY: Float, factor: Float) =
        remote.call(SurfaceMethod.Scale) {
            writeFloat(focusX)
            writeFloat(focusY)
            writeFloat(factor)
        }

    fun click(x: Float, y: Float) =
        remote.call(SurfaceMethod.Click) {
            writeFloat(x)
            writeFloat(y)
        }
}
