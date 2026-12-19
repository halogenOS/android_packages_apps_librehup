// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.content.BroadcastReceiver
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.content.pm.ResolveInfo
import android.graphics.Rect
import android.os.Handler
import android.os.HandlerThread
import android.view.Surface
import java.util.concurrent.Executor

internal class TemplatedApps(private val context: Context, hostId: Long) {
    private val host = TemplatedAppsHost(hostId)
    private val thread = HandlerThread("templated-apps").apply { start() }
    private val handler = Handler(thread.looper)
    private val callbacks = Executor { if (!handler.post(it)) warn("The templated apps closed before a callback ran") }
    private val images = TemplatedAppImages(context, host)
    private val hardware = VehicleHardware()
    private val starts = TemplatedAppStarts(context)
    private val configuration = TemplatedAppConfiguration(context)
    private val shared = TemplatedAppSharedState(context, handler, images, hardware, starts, configuration)
    private val sessions = HashMap<SessionToken, TemplatedAppSession>()
    private val packagesChanged = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            intent.data?.schemeSpecificPart?.let { changed -> NativeEntry.templatedAppsChanged(host.id, changed) }
        }
    }

    init {
        val changes = IntentFilter().apply {
            addAction(Intent.ACTION_PACKAGE_ADDED)
            addAction(Intent.ACTION_PACKAGE_CHANGED)
            addAction(Intent.ACTION_PACKAGE_REPLACED)
            addAction(Intent.ACTION_PACKAGE_REMOVED)
            addDataScheme("package")
        }
        context.registerReceiver(packagesChanged, changes, Context.RECEIVER_NOT_EXPORTED)
    }

    private fun post(call: () -> Unit) {
        if (!handler.post { runSurvivingFailure(call) }) warn("The templated apps closed before a call ran")
    }

    private fun runSurvivingFailure(call: () -> Unit) {
        try {
            call()
        } catch (failure: Exception) {
            warn("A call of the templated apps failed", failure)
        }
    }

    private fun onSession(session: Long, call: TemplatedAppSession.() -> Unit) = post {
        val token = SessionToken(host, session)
        sessions[token]?.let { hosted -> token.reporting { hosted.call() } }
    }

    fun listApps() = post {
        val services = context.packageManager.queryIntentServices(
            Intent(TemplatedAppProtocol.SERVICE_ACTION),
            PackageManager.ResolveInfoFlags.of(PackageManager.GET_RESOLVED_FILTER.toLong()),
        ).sortedWith(compareBy({ it.serviceInfo.packageName }, { it.serviceInfo.name }))
        images.use(
            ImageOwner.Listing,
            appPackage = null,
            write = { use -> listingJson(services, use) },
            deliver = { json -> NativeEntry.templatedAppsListed(host.id, json) },
        )
    }

    private fun listingJson(services: List<ResolveInfo>, use: ImageUse) =
        wireJson {
            array(services) { resolved ->
                val service = resolved.serviceInfo
                obj {
                    field("package", service.packageName)
                    field("service", service.name)
                    field("label", resolved.loadLabel(context.packageManager).toString())
                    field("icon", use.keyOf(resolved.loadIcon(context.packageManager))?.value)
                    val categories = resolved.filter?.categoriesIterator()?.asSequence().orEmpty().toList()
                    val kinds = categories.mapNotNull { spellingOf<TemplatedAppKindSpelling, String>(it) }.distinct()
                    array("kinds", kinds) {
                        string(it.wire)
                    }
                }
            }
        }

    fun bind(session: Long, packageName: String, serviceName: String) = post {
        val token = SessionToken(host, session)
        sessions.remove(token)?.close()
        val service = ComponentName(packageName, serviceName)
        val opening = token.calling {
            val uid = TemplatedAppSession.uidOf(context, service)
            TemplatedAppSession(token, service, uid, shared).takeIf { it.open(callbacks) }
        }
        opening.onSuccess { opened -> opened?.let { sessions[token] = it } }
        opening.onFailure { NativeEntry.templatedAppBindRefused(host.id, session) }
    }

    fun unbind(session: Long) = post { sessions.remove(SessionToken(host, session))?.close() }

    fun resume(session: Long) = onSession(session) { resume() }

    fun pause(session: Long) = onSession(session) { pause() }

    fun startNewTask(session: Long) = onSession(session) { startNewTask() }

    fun stopNavigation(session: Long) = onSession(session) { stopNavigation() }

    fun tapAction(session: Long, action: Long) = onSession(session) { tap(TargetId(action)) }

    fun selectRow(session: Long, row: Long) = onSession(session) { tap(TargetId(row)) }

    fun toggleRow(session: Long, row: Long, checked: Boolean) = onSession(session) { toggle(TargetId(row), checked) }

    fun selectGridItem(session: Long, item: Long) = onSession(session) { tap(TargetId(item)) }

    fun tapChip(session: Long, chip: Long) = onSession(session) { tap(TargetId(chip)) }

    fun selectTab(session: Long, contentId: String) = onSession(session) { selectTab(contentId) }

    fun changeSearchText(session: Long, text: String) = onSession(session) { changeSearchText(text) }

    fun submitSearch(session: Long, text: String) = onSession(session) { submitSearch(text) }

    fun submitSignIn(session: Long, text: String) = onSession(session) { submitSignIn(text) }

    fun dialDigit(session: Long, key: Char) = onSession(session) { dialDigit(key) }

    fun changePhoneNumber(session: Long, number: String) = onSession(session) { changePhoneNumber(number) }

    fun scrollMap(session: Long, distanceX: Double, distanceY: Double) =
        onSession(session) { scrollMap(distanceX, distanceY) }

    fun flingMap(session: Long, velocityX: Double, velocityY: Double) =
        onSession(session) { flingMap(velocityX, velocityY) }

    fun scaleMap(session: Long, focusX: Double, focusY: Double, factor: Double) =
        onSession(session) { scaleMap(focusX, focusY, factor) }

    fun clickMap(session: Long, x: Double, y: Double) = onSession(session) { clickMap(x, y) }

    fun changePanMode(session: Long, panning: Boolean) = onSession(session) { changePanMode(panning) }

    fun dismissAlert(session: Long, alert: Int) = onSession(session) { dismissAlertByUser(alert) }

    fun refreshContent(session: Long) = onSession(session) { refreshContent() }

    fun back(session: Long) = onSession(session) { back() }

    fun changeVisibleArea(session: Long, left: Int, top: Int, right: Int, bottom: Int) =
        onSession(session) { changeVisibleArea(Rect(left, top, right, bottom)) }

    fun showMap(session: Long, surface: Surface, width: Int, height: Int, dpi: Int) =
        onSession(session) { showMap(surface, width, height, dpi) }

    fun hideMap(session: Long) = onSession(session) { hideMap() }

    fun scheduleToastEnd(session: Long, millis: Long) = onSession(session) { scheduleToastEnd(millis) }

    fun deliverStart(request: Long, session: Long) = post {
        val intent = starts.take(StartRequest(request)) ?: return@post
        val token = SessionToken(host, session)
        sessions[token]?.let { target -> token.reporting { target.deliver(intent) } }
    }

    fun dialStart(request: Long) = post { starts.dial(StartRequest(request)) }

    fun refuseStart(request: Long) = post { starts.refuse(StartRequest(request)) }

    fun setSpeed(metersPerSecond: Double) = post { hardware.setSpeed(metersPerSecond) }

    fun dropSpeed() = post { hardware.setSpeed(null) }

    fun setFuel(percent: Double) = post { hardware.setFuel(percent) }

    fun dropFuel() = post { hardware.setFuel(null) }

    fun setLocation(latitude: Double, longitude: Double) =
        post { hardware.setLocation(latitude, longitude, accuracyMeters = null) }

    fun setLocationWithAccuracy(latitude: Double, longitude: Double, meters: Double) =
        post { hardware.setLocation(latitude, longitude, accuracyMeters = meters) }

    fun dropLocation() = post { hardware.dropLocation() }

    fun setDisplay(widthDp: Int, heightDp: Int, densityDpi: Int, nightMode: Boolean) = post {
        configuration.show(VehicleDisplay(widthDp, heightDp, densityDpi, nightMode))
        sessions.forEach { (token, hosted) -> token.reporting(hosted::changeConfiguration) }
    }

    fun close() {
        context.unregisterReceiver(packagesChanged)
        post {
            runSurvivingFailure(images::endReports)
            sessions.values.forEach { session -> runSurvivingFailure(session::close) }
            sessions.clear()
            images.release(ImageOwner.Listing)
        }
        thread.quitSafely()
    }
}
