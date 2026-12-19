// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.app.ActivityOptions
import android.companion.AssociationInfo
import android.companion.AssociationRequest
import android.companion.CompanionDeviceManager
import android.companion.virtual.VirtualDeviceManager
import android.companion.virtual.VirtualDeviceManager.ActivityListener
import android.companion.virtual.VirtualDeviceManager.VirtualDevice
import android.companion.virtual.VirtualDeviceParams
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.IntentSender
import android.content.pm.ActivityInfo
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Insets
import android.graphics.PixelFormat
import android.graphics.drawable.Drawable
import android.hardware.display.DisplayManager
import android.hardware.display.VirtualDisplay
import android.hardware.display.VirtualDisplayConfig
import android.hardware.input.VirtualDpad
import android.hardware.input.VirtualDpadConfig
import android.hardware.input.VirtualKeyEvent
import android.hardware.input.VirtualTouchEvent
import android.hardware.input.VirtualTouchscreen
import android.hardware.input.VirtualTouchscreenConfig
import android.os.Handler
import android.os.HandlerThread
import android.os.UserHandle
import android.view.Surface
import android.view.View
import android.view.WindowInsets
import android.view.WindowManager
import java.util.concurrent.CompletableFuture
import java.util.concurrent.ExecutionException
import java.util.concurrent.Executor
import java.util.concurrent.FutureTask

internal data class DisplaySize(val width: Int, val height: Int, val densityDpi: Int)

internal class DisplayInsets(val left: Int, val top: Int, val right: Int, val bottom: Int) {
    fun toInsets(): Insets = Insets.of(left, top, right, bottom)
}

internal class DisplayValues(
    val size: DisplaySize,
    val insets: DisplayInsets,
    val nightMode: Boolean,
)

internal class DisplayTouch(
    val pointer: Int,
    val action: Int,
    val tool: Int,
    val x: Float,
    val y: Float,
    val eventTimeNanos: Long,
)

internal class ActivityIcon(val png: ByteArray, val width: Int, val height: Int)

internal class LaunchableActivity(
    val packageName: String,
    val className: String,
    val label: String,
    val icon: ActivityIcon?,
)

internal class ActivityCatalog(private val context: Context) {
    fun queryLaunchable(): List<ActivityInfo> {
        val launcherEntries = Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER)
        return context.packageManager
            .queryIntentActivities(launcherEntries, PackageManager.ResolveInfoFlags.of(0))
            .map { it.activityInfo }
            .filter { it.packageName != context.packageName }
    }

    fun launchable(): Array<LaunchableActivity> {
        val packages = context.packageManager
        return queryLaunchable()
            .map { activity ->
                LaunchableActivity(
                    packageName = activity.packageName,
                    className = activity.name,
                    label = activity.loadLabel(packages).toString(),
                    icon = activity.loadIcon(packages).toIcon(),
                )
            }
            .toTypedArray()
    }
}

private fun Drawable.toIcon(): ActivityIcon? {
    if (intrinsicWidth <= 0 || intrinsicHeight <= 0) {
        return null
    }
    val bitmap = Bitmap.createBitmap(intrinsicWidth, intrinsicHeight, Bitmap.Config.ARGB_8888)
    return try {
        setBounds(0, 0, bitmap.width, bitmap.height)
        draw(Canvas(bitmap))
        bitmap.encodePng()?.let { png -> ActivityIcon(png, bitmap.width, bitmap.height) }
    } finally {
        bitmap.recycle()
    }
}

internal class HostedActivities(
    private val context: Context,
    private val registration: Long,
    private val refreshRate: Float,
) {
    private val windowThread = WindowThread()
    private val displays = mutableMapOf<Int, HostedDisplay>()
    private var device: VirtualDevice? = null
    private var activityTracker: DisplayActivityTracker? = null

    fun open(
        packageName: String,
        className: String,
        values: DisplayValues,
        surface: Surface,
        shown: Boolean,
    ): Int {
        val device = surface.releasedOnFailure { device ?: createDevice().also { device = it } }
        val display = try {
            HostedDisplay.open(
                context,
                device,
                windowThread,
                refreshRate,
                values.size,
                values.insets.toInsets(),
                surface,
                ComponentName(packageName, className),
                shown,
            )
        } catch (failure: Throwable) {
            throw failure.afterCleanup(::closeDeviceWhenUnused)
        }
        displays[display.id] = display
        activityTracker?.register(display.id)
        try {
            display.setNightMode(values.nightMode)
            if (shown) {
                launchIfPending(display)
            }
        } catch (failure: Throwable) {
            throw failure.afterCleanup { close(display.id) }
        }
        return display.id
    }

    fun reopen(display: Int, values: DisplayValues, surface: Surface, shown: Boolean) {
        val hosted = surface.releasedOnFailure { displays.getValue(display) }
        hosted.reattach(values, surface, shown)
        if (shown) {
            hosted.schedulePendingLaunch()
            try {
                launchIfPending(hosted)
            } catch (failure: Throwable) {
                throw failure.afterCleanup(hosted::park)
            }
        } else if (activityTracker?.isAwaitingLaunch(display) == true) {
            hosted.schedulePendingLaunch()
        } else {
            hosted.clearPendingLaunch()
        }
    }

    fun park(display: Int) = displays.getValue(display).park()

    fun resize(display: Int, size: DisplaySize, surface: Surface) =
        surface.releasedOnFailure { displays.getValue(display) }.resize(size, surface)

    fun setInsets(display: Int, insets: DisplayInsets) =
        displays.getValue(display).setInsets(insets.toInsets())

    fun setNightMode(display: Int, nightMode: Boolean) =
        displays.getValue(display).setNightMode(nightMode)

    fun show(display: Int) {
        val hosted = displays.getValue(display)
        hosted.attachSurface()
        launchIfPending(hosted)
    }

    fun stop(display: Int) = displays.getValue(display).stop()

    fun touch(display: Int, touch: DisplayTouch) =
        displays.getValue(display).touch(
            VirtualTouchEvent.Builder()
                .setPointerId(touch.pointer)
                .setAction(touch.action)
                .setToolType(touch.tool)
                .setX(touch.x)
                .setY(touch.y)
                .setPressure(TOUCH_PRESSURE)
                .setMajorAxisSize(TOUCH_MAJOR_AXIS)
                .setEventTimeNanos(touch.eventTimeNanos)
                .build(),
        )

    fun pressKey(display: Int, keyCode: Int) = displays.getValue(display).pressKey(keyCode)

    fun close(display: Int) = closeEach(
        {
            activityTracker?.unregister(display)
            displays.remove(display)?.close()
        },
        ::closeDeviceWhenUnused,
    )

    fun closeAll() = closeEach(
        *displays.keys.toList().map { display -> { close(display) } }.toTypedArray(),
        ::closeDeviceWhenUnused,
        windowThread::quit,
    )

    private fun launchIfPending(hosted: HostedDisplay) {
        val target = hosted.pendingLaunch ?: return
        val tracker = activityTracker
        if (tracker != null && !tracker.beginLaunch(hosted.id)) {
            hosted.clearPendingLaunch()
            return
        }
        try {
            hosted.launch(context, target)
        } catch (failure: Throwable) {
            tracker?.markAtHome(hosted.id)
            throw failure
        }
        hosted.clearPendingLaunch()
    }

    private fun createDevice(): VirtualDevice {
        val homeComponent = ComponentName(context, HostedDisplayHomeActivity::class.java)
        val devices = context.getSystemService(VirtualDeviceManager::class.java)
        val device = devices.createVirtualDevice(
            automotiveProjectionAssociation(context),
            VirtualDeviceParams.Builder()
                .setLockState(VirtualDeviceParams.LOCK_STATE_ALWAYS_UNLOCKED)
                .setHomeComponent(homeComponent)
                .setInputMethodComponent(ComponentName(context, HostedInputMethod::class.java))
                .build(),
        )
        val tracker = DisplayActivityTracker(registration, homeComponent)
        device.addActivityListener(Executor(Runnable::run), tracker)
        activityTracker = tracker
        return device
    }

    private fun closeDeviceWhenUnused() {
        if (displays.isEmpty()) {
            device?.close()
            device = null
            activityTracker = null
        }
    }
}

private class WindowThread {
    private val thread = HandlerThread("hosted-activities").apply { start() }
    private val handler = Handler(thread.looper)

    fun <T> run(call: () -> T): T {
        val task = FutureTask(call)
        check(handler.post(task)) { "the window thread of the hosted activities has quit" }
        return try {
            task.get()
        } catch (failure: ExecutionException) {
            throw failure.cause ?: failure
        }
    }

    fun quit() {
        thread.quitSafely()
    }
}

private class HostedDisplay private constructor(
    private val device: VirtualDevice,
    private val inputs: DisplayInputs,
    private val display: VirtualDisplay,
    private val insets: InsetsWindow,
    private var surface: Surface?,
    private var size: DisplaySize,
    private var touchscreen: VirtualTouchscreen,
    private val dpad: VirtualDpad,
    private val launchActivity: ComponentName,
    pendingLaunch: ComponentName?,
) {
    val id: Int get() = display.display.displayId
    var pendingLaunch: ComponentName? = pendingLaunch
        private set

    fun schedulePendingLaunch() {
        pendingLaunch = launchActivity
    }

    fun clearPendingLaunch() {
        pendingLaunch = null
    }

    fun launch(context: Context, activity: ComponentName) {
        val intent = Intent(Intent.ACTION_MAIN)
            .addCategory(Intent.CATEGORY_LAUNCHER)
            .setComponent(activity)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_RESET_TASK_IF_NEEDED)
        val options = ActivityOptions.makeBasic().setLaunchDisplayId(id)
        info("launching ${activity.flattenToShortString()} on display $id")
        context.startActivity(intent, options.toBundle())
    }

    fun park() = closeEach(
        { display.setSurface(null) },
        {
            surface?.release()
            surface = null
        },
    )

    fun reattach(values: DisplayValues, surface: Surface, shown: Boolean) {
        val newSize = values.size
        val resized = if (newSize != size) {
            surface.releasedOnFailure {
                inputs.touchscreen(newSize).also { created ->
                    try {
                        display.resize(newSize.width, newSize.height, newSize.densityDpi)
                    } catch (failure: Throwable) {
                        throw failure.afterCleanup(created::close)
                    }
                }
            }
        } else {
            null
        }
        val oldSurface = this.surface
        val oldTouchscreen = if (resized != null) touchscreen else null
        this.surface = surface
        if (resized != null) {
            size = newSize
            touchscreen = resized
        }
        try {
            closeEach(
                { oldSurface?.release() },
                { oldTouchscreen?.close() },
            )
            display.setSurface(if (shown) surface else null)
            setInsets(values.insets.toInsets())
            setNightMode(values.nightMode)
        } catch (failure: Throwable) {
            throw failure.afterCleanup(::park)
        }
    }

    fun resize(size: DisplaySize, surface: Surface) {
        val resized = surface.releasedOnFailure {
            inputs.touchscreen(size).also { resized ->
                try {
                    display.resize(size.width, size.height, size.densityDpi)
                    if (display.surface != null) {
                        display.setSurface(surface)
                    }
                } catch (failure: Throwable) {
                    throw failure.afterCleanup(resized::close)
                }
            }
        }
        val oldSurface = this.surface
        val oldTouchscreen = touchscreen
        this.surface = surface
        this.size = size
        touchscreen = resized
        closeEach({ oldSurface?.release() }, oldTouchscreen::close)
    }

    fun setInsets(covered: Insets) = insets.declare(covered)

    fun setNightMode(nightMode: Boolean) = DisplayUiMode.applyNightMode(device, id, nightMode)

    fun attachSurface() {
        val current = surface
        if (current != null && display.surface !== current) {
            display.setSurface(current)
        }
    }

    fun stop() = display.setSurface(null)

    fun touch(event: VirtualTouchEvent) = touchscreen.sendTouchEvent(event)

    fun pressKey(keyCode: Int) {
        listOf(VirtualKeyEvent.ACTION_DOWN, VirtualKeyEvent.ACTION_UP).forEach { action ->
            dpad.sendKeyEvent(VirtualKeyEvent.Builder().setAction(action).setKeyCode(keyCode).build())
        }
    }

    fun close() = closeEach(
        touchscreen::close,
        dpad::close,
        insets::remove,
        display::release,
        { surface?.release() },
    )

    companion object {
        fun open(
            context: Context,
            device: VirtualDevice,
            windowThread: WindowThread,
            refreshRate: Float,
            size: DisplaySize,
            covered: Insets,
            surface: Surface,
            activity: ComponentName,
            shown: Boolean,
        ): HostedDisplay {
            val opened = mutableListOf<() -> Unit>(surface::release)
            try {
                val config = VirtualDisplayConfig.Builder(context.ownLabel(), size.width, size.height, size.densityDpi)
                    .setFlags(
                        DisplayManager.VIRTUAL_DISPLAY_FLAG_TRUSTED or
                            DisplayManager.VIRTUAL_DISPLAY_FLAG_SECURE or
                            DisplayManager.VIRTUAL_DISPLAY_FLAG_OWN_CONTENT_ONLY,
                    )
                    .setHomeSupported(true)
                    .setRequestedRefreshRate(refreshRate)
                    .setSurface(if (shown) surface else null)
                    .build()
                val display = checkNotNull(device.createVirtualDisplay(config, null, null)) {
                    "the virtual device made no display"
                }.also { opened += it::release }
                val inputs = DisplayInputs(context, device, display.display.displayId)
                val touchscreen = inputs.touchscreen(size).also { opened += it::close }
                val dpad = inputs.dpad().also { opened += it::close }
                val insets = InsetsWindow.add(context, display, windowThread, covered)
                return HostedDisplay(
                    device = device,
                    inputs = inputs,
                    display = display,
                    insets = insets,
                    surface = surface,
                    size = size,
                    touchscreen = touchscreen,
                    dpad = dpad,
                    launchActivity = activity,
                    pendingLaunch = activity,
                )
            } catch (failure: Throwable) {
                throw failure.afterCleanup { closeEach(*opened.asReversed().toTypedArray()) }
            }
        }
    }
}

private class DisplayInputs(context: Context, private val device: VirtualDevice, val display: Int) {
    private val namePrefix = "${context.packageName} $display"
    private var touchscreens = 0

    fun touchscreen(size: DisplaySize): VirtualTouchscreen {
        touchscreens += 1
        return device.createVirtualTouchscreen(
            VirtualTouchscreenConfig.Builder(size.width, size.height)
                .setAssociatedDisplayId(display)
                .setInputDeviceName("$namePrefix touchscreen $touchscreens")
                .build(),
        )
    }

    fun dpad(): VirtualDpad =
        device.createVirtualDpad(
            VirtualDpadConfig.Builder()
                .setAssociatedDisplayId(display)
                .setInputDeviceName("$namePrefix dpad")
                .build(),
        )
}

private inline fun <T> Surface.releasedOnFailure(call: () -> T): T =
    try {
        call()
    } catch (failure: Throwable) {
        throw failure.afterCleanup { release() }
    }

private inline fun Throwable.afterCleanup(cleanup: () -> Unit): Throwable = apply {
    try {
        cleanup()
    } catch (cleanupFailure: Throwable) {
        addSuppressed(cleanupFailure)
    }
}

private fun closeEach(vararg closes: () -> Unit) {
    val failure = closes.fold(null as Throwable?) { failure, close ->
        try {
            close()
            failure
        } catch (closeFailure: Throwable) {
            failure?.apply { addSuppressed(closeFailure) } ?: closeFailure
        }
    }
    failure?.let { throw it }
}

private fun Context.ownLabel(): String = applicationInfo.loadLabel(packageManager).toString()

private class InsetsWindow private constructor(
    private val windows: WindowManager,
    private val view: View,
    private val params: WindowManager.LayoutParams,
    private val windowThread: WindowThread,
) {
    fun declare(covered: Insets) = windowThread.run {
        params.setInsetsParams(edgeInsets(covered))
        windows.updateViewLayout(view, params)
    }

    fun remove() = windowThread.run { windows.removeViewImmediate(view) }

    companion object {
        fun add(
            context: Context,
            display: VirtualDisplay,
            windowThread: WindowThread,
            covered: Insets,
        ): InsetsWindow {
            val windowContext = context.createDisplayContext(display.display)
                .createWindowContext(WindowManager.LayoutParams.TYPE_STATUS_BAR, null)
            val windows = windowContext.getSystemService(WindowManager::class.java)
            val params = WindowManager.LayoutParams(
                WindowManager.LayoutParams.MATCH_PARENT,
                WindowManager.LayoutParams.MATCH_PARENT,
                WindowManager.LayoutParams.TYPE_STATUS_BAR,
                WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE or
                    WindowManager.LayoutParams.FLAG_NOT_TOUCHABLE,
                PixelFormat.TRANSPARENT,
            ).apply {
                fitInsetsTypes = 0
                setInsetsParams(edgeInsets(covered))
            }
            val view = View(windowContext)
            windowThread.run { windows.addView(view, params) }
            return InsetsWindow(windows, view, params, windowThread)
        }

        private fun edgeInsets(covered: Insets): List<WindowManager.InsetsParams> =
            listOf(
                Insets.of(covered.left, 0, 0, 0),
                Insets.of(0, covered.top, 0, 0),
                Insets.of(0, 0, covered.right, 0),
                Insets.of(0, 0, 0, covered.bottom),
            ).map { edge ->
                WindowManager.InsetsParams(WindowInsets.Type.navigationBars()).setInsetsSize(edge)
            }
    }
}

private fun automotiveProjectionAssociation(context: Context): Int {
    val companions = context.getSystemService(CompanionDeviceManager::class.java)
    val profile = AssociationRequest.DEVICE_PROFILE_AUTOMOTIVE_PROJECTION
    companions.myAssociations
        .filter { it.isSelfManaged && it.deviceProfile == profile }
        .minOfOrNull(AssociationInfo::getId)
        ?.let { return it }
    val request = AssociationRequest.Builder()
        .setDeviceProfile(profile)
        .setSelfManaged(true)
        .setDisplayName(context.ownLabel())
        .build()
    val created = CompletableFuture<Int>()
    companions.associate(
        request,
        Executor(Runnable::run),
        object : CompanionDeviceManager.Callback() {
            override fun onAssociationCreated(association: AssociationInfo) {
                created.complete(association.id)
            }

            override fun onAssociationPending(intentSender: IntentSender) {
                created.completeExceptionally(
                    IllegalStateException("the automotive projection association needs a confirmation"),
                )
            }

            override fun onFailure(error: CharSequence?) {
                created.completeExceptionally(
                    IllegalStateException("the automotive projection association failed: $error"),
                )
            }
        },
    )
    return try {
        created.get()
    } catch (failure: ExecutionException) {
        throw failure.cause ?: failure
    }
}

private const val TOUCH_PRESSURE = 255f

private const val TOUCH_MAJOR_AXIS = 1f

private sealed interface DisplayActivityState {
    data object PendingLaunch : DisplayActivityState
    data object Launching : DisplayActivityState
    data object ShowingApp : DisplayActivityState
    data object AtHome : DisplayActivityState
}

private class DisplayActivityTracker(
    private val registration: Long,
    private val homeComponent: ComponentName,
) : ActivityListener {
    private val lock = Any()
    private val states = mutableMapOf<Int, DisplayActivityState>()

    fun register(displayId: Int) {
        synchronized(lock) {
            states[displayId] = DisplayActivityState.PendingLaunch
        }
    }

    fun unregister(displayId: Int) {
        synchronized(lock) {
            states.remove(displayId)
        }
    }

    fun isAwaitingLaunch(displayId: Int): Boolean = synchronized(lock) {
        when (states[displayId]) {
            DisplayActivityState.PendingLaunch, DisplayActivityState.AtHome -> true
            DisplayActivityState.Launching, DisplayActivityState.ShowingApp, null -> false
        }
    }

    fun beginLaunch(displayId: Int): Boolean =
        transition(displayId) { state ->
            when (state) {
                DisplayActivityState.PendingLaunch, DisplayActivityState.AtHome ->
                    DisplayActivityState.Launching to true
                DisplayActivityState.Launching, DisplayActivityState.ShowingApp ->
                    state to false
            }
        } == true

    fun markAtHome(displayId: Int) {
        transition(displayId) { _ -> DisplayActivityState.AtHome to Unit }
    }

    override fun onDisplayEmpty(displayId: Int) {
        notifyEmptied(displayId, "has no activity left", includeLaunching = true)
    }

    @Deprecated("ActivityListener declares this deprecated callback abstract")
    override fun onTopActivityChanged(displayId: Int, topActivity: ComponentName) = Unit

    override fun onTopActivityChanged(displayId: Int, topActivity: ComponentName, userId: Int) {
        if (topActivity == homeComponent) {
            notifyEmptied(displayId, "returned to sentinel home", includeLaunching = false)
        } else {
            val shouldForeground = transition(displayId) { state ->
                when (state) {
                    DisplayActivityState.AtHome -> DisplayActivityState.ShowingApp to true
                    DisplayActivityState.PendingLaunch,
                    DisplayActivityState.Launching,
                    DisplayActivityState.ShowingApp,
                    -> DisplayActivityState.ShowingApp to false
                }
            } == true
            if (shouldForeground) {
                info("display $displayId foregrounded ${topActivity.flattenToShortString()}")
                HostedActivitiesNative.activityForegrounded(
                    registration,
                    displayId,
                    topActivity.packageName,
                )
            } else {
                info("display $displayId now shows ${topActivity.flattenToShortString()}")
            }
        }
    }

    override fun onActivityLaunchBlocked(
        displayId: Int,
        componentName: ComponentName,
        user: UserHandle,
        intentSender: IntentSender?,
    ) {
        warn("display $displayId blocked launch of ${componentName.flattenToShortString()}")
        notifyEmptied(displayId, "had its activity launch blocked", includeLaunching = true)
    }

    private fun notifyEmptied(displayId: Int, reason: String, includeLaunching: Boolean) {
        val emptied = transition(displayId) { state ->
            val shouldNotify = when (state) {
                DisplayActivityState.ShowingApp -> true
                DisplayActivityState.Launching -> includeLaunching
                DisplayActivityState.PendingLaunch, DisplayActivityState.AtHome -> false
            }
            if (shouldNotify) DisplayActivityState.AtHome to true else state to false
        } == true
        if (emptied) {
            info("display $displayId $reason")
            HostedActivitiesNative.displayEmptied(registration, displayId)
        }
    }

    private inline fun <T> transition(
        displayId: Int,
        update: (DisplayActivityState) -> Pair<DisplayActivityState, T>,
    ): T? = synchronized(lock) {
        val current = states[displayId] ?: return null
        val (next, result) = update(current)
        states[displayId] = next
        result
    }
}

private object HostedActivitiesNative {
    external fun displayEmptied(registration: Long, display: Int)
    external fun activityForegrounded(registration: Long, display: Int, topPackage: String)
}
