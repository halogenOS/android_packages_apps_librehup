// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.graphics.Rect
import android.os.Handler
import android.os.IBinder
import android.view.Surface
import java.util.concurrent.Executor
import java.util.concurrent.atomic.AtomicBoolean

internal class TemplatedAppSharedState(
    val context: Context,
    val handler: Handler,
    val images: TemplatedAppImages,
    val hardware: VehicleHardware,
    val starts: TemplatedAppStarts,
    val configuration: TemplatedAppConfiguration,
)

private class HostedTemplatedApp(val app: TemplatedAppProxy, val manager: AppManagerProxy)

internal class TemplatedAppSession(
    token: SessionToken,
    private val service: ComponentName,
    uid: AppUid,
    private val shared: TemplatedAppSharedState,
) : TemplatedAppHostCalls, TemplatedAppLinkEvents {
    private val ended = AtomicBoolean(false)
    private val calls = TemplatedAppCalls(token, shared.handler, uid, ended)
    private val token = calls.token
    private val context = shared.context
    private val ids = TargetIds()
    private val texts = TemplatedAppTexts(context.resources.configuration.locales[0])
    private val binders = TemplatedAppHostBinders(calls, this, shared.hardware)
    private val map = TemplatedAppMap(calls)
    private val notices =
        TemplatedAppNotices(context, calls, shared.images, service.packageName, ::writerOf) { binders.startCarApp }
    private var link: TemplatedAppLink? = null
    private var connected: TemplatedAppProxy? = null
    private var created: TemplatedAppProxy? = null
    private var hosted: HostedTemplatedApp? = null
    private var navigationManager: NavigationManagerProxy? = null
    private var screenTargets = ScreenTargets()
    private var fetching = false
    private var fetchAgain = false
    private var generation = 0L

    fun open(callbacks: Executor): Boolean =
        when (val opening = context.openTemplatedAppLink(service, callbacks, this)) {
            is TemplatedAppLinkOpening.Opened -> {
                link = opening.link
                true
            }
            is TemplatedAppLinkOpening.Refused -> {
                opening.failure?.let { NativeEntry.templatedAppCallFailed(token.host.id, token.value, it) }
                NativeEntry.templatedAppBindRefused(token.host.id, token.value)
                false
            }
        }

    fun close() {
        ended.set(true)
        generation++
        listOf<() -> Unit>(
            map::close,
            notices::close,
            { shared.hardware.forget(token) },
            { shared.starts.forget(token) },
            { shared.images.releaseSession(token) },
            { link?.close() },
        ).forEach { step -> token.reporting(step) }
        link = null
    }

    private inline fun whileOpen(event: () -> Unit) = token.reporting { if (!ended.get()) event() }

    override fun connected(templatedApp: IBinder) = whileOpen {
        val app = TemplatedAppProxy(templatedApp)
        connected = app
        val hostPackage = requireNotNull(link) { "The templated app connected without a binding" }.hostPackage
        app.askAppInfo(
            calls.replied(
                "getAppInfo",
                onSuccess = { info -> handshake(app, hostPackage, AppInfo.decode(info, "getAppInfo")) },
                onFailure = { refuse(app, it) },
            ),
        )
    }

    private fun handshake(app: TemplatedAppProxy, hostPackage: String, info: AppInfo) {
        if (connected !== app) return
        val level = minOf(TemplatedAppProtocol.hostApiLevels.last, info.latestCarAppApiLevel)
        if (level < info.minCarAppApiLevel || level !in TemplatedAppProtocol.hostApiLevels) {
            return NativeEntry.templatedAppRefused(token.host.id, token.value)
        }
        app.completeHandshake(
            HandshakeInfo(hostPackageName = hostPackage, hostCarAppApiLevel = level),
            calls.replied(
                "onHandshakeCompleted",
                onSuccess = { create(app, level) },
                onFailure = { refuse(app, it) },
            ),
        )
    }

    private fun create(app: TemplatedAppProxy, level: Int) {
        if (connected !== app) return
        val intent = Intent(TemplatedAppProtocol.SERVICE_ACTION).setComponent(service)
        val configuration = shared.configuration.current()
        app.create(
            binders.root,
            intent,
            configuration,
            calls.replied(
                "onAppCreate",
                onSuccess = {
                    created(app, configuration)
                    manage(app, level)
                },
                onFailure = { refuse(app, it) },
            ),
        )
    }

    private fun created(app: TemplatedAppProxy, configuration: Configuration) {
        if (connected !== app) return
        created = app
        if (shared.configuration.current() != configuration) changeConfiguration()
    }

    fun changeConfiguration() =
        created?.changeConfiguration(shared.configuration.current(), calls.replied("onConfigurationChanged"))

    private fun manage(app: TemplatedAppProxy, level: Int) {
        if (connected !== app) return
        app.askManager(
            TemplatedHostService.App,
            calls.replied(
                "getManager",
                onSuccess = { manager ->
                    if (connected === app) {
                        val proxy = AppManagerProxy(TemplatedPrimitives.binder.decode(manager, "getManager"))
                        hosted = HostedTemplatedApp(app, proxy)
                        NativeEntry.templatedAppHandshook(token.host.id, token.value, level)
                        fetchTemplate()
                    }
                },
                onFailure = { refuse(app, it) },
            ),
        )
    }

    private fun refuse(app: TemplatedAppProxy, failure: Exception) {
        NativeEntry.templatedAppCallFailed(token.host.id, token.value, failure)
        if (connected === app) NativeEntry.templatedAppRefused(token.host.id, token.value)
    }

    override fun disconnected() = whileOpen {
        forgetApp()
        NativeEntry.templatedAppDisconnected(token.host.id, token.value)
    }

    override fun bindingDied() = whileOpen {
        forgetApp()
        NativeEntry.templatedAppBindingDied(token.host.id, token.value)
    }

    override fun noBinder() = whileOpen {
        forgetApp()
        NativeEntry.templatedAppNoBinder(token.host.id, token.value)
    }

    private fun forgetApp() {
        connected = null
        created = null
        hosted = null
        navigationManager = null
        fetching = false
        fetchAgain = false
        generation++
        screenTargets = ScreenTargets()
        shared.hardware.forget(token)
        notices.close()
        map.forget()
    }

    fun resume() = hosted?.app?.let { app ->
        app.start(calls.replied("onAppStart"))
        app.resume(calls.replied("onAppResume"))
    }

    fun pause() = hosted?.app?.let { app ->
        app.pause(calls.replied("onAppPause"))
        app.stop(calls.replied("onAppStop"))
    }

    fun startNewTask() = deliver(Intent(TemplatedAppProtocol.SERVICE_ACTION).setComponent(service))

    fun deliver(intent: Intent) = hosted?.app?.deliver(intent, calls.replied("onNewIntent"))

    fun stopNavigation() {
        navigationManager?.let { return it.stopNavigation(calls.replied("onStopNavigation")) }
        val app = hosted?.app ?: return
        app.askManager(
            TemplatedHostService.Navigation,
            calls.replied("getManager") { response ->
                if (hosted?.app !== app) return@replied
                val manager = NavigationManagerProxy(TemplatedPrimitives.binder.decode(response, "getManager"))
                navigationManager = manager
                manager.stopNavigation(calls.replied("onStopNavigation"))
            },
        )
    }

    override fun invalidate() = fetchTemplate()

    private fun fetchTemplate() {
        val manager = hosted?.manager ?: return
        if (fetching) {
            fetchAgain = true
            return
        }
        fetching = true
        val fetched = ++generation
        try {
            manager.askTemplate(
                calls.replied(
                    "getTemplate",
                    onSuccess = { response -> templateArrived(fetched, response) },
                    onFailure = { failure -> templateFailed(fetched, failure) },
                ),
            )
        } catch (failure: Exception) {
            templateFailed(fetched, failure)
        }
    }

    private fun templateFailed(fetched: Long, failure: Exception) {
        NativeEntry.templatedAppCallFailed(token.host.id, token.value, failure)
        if (fetched != generation) return
        fetching = false
        if (fetchAgain) {
            fetchAgain = false
            fetchTemplate()
        }
    }

    private fun templateArrived(fetched: Long, response: BundledValue?) {
        if (fetched != generation) return
        fetching = false
        if (fetchAgain) {
            fetchAgain = false
            return fetchTemplate()
        }
        val wrapper = TemplateWrapper.decode(response, "getTemplate")
        calls.loadSectionItems(wrapper.template) { items ->
            if (fetched == generation) showScreen(wrapper, items)
        }
    }

    private fun showScreen(wrapper: TemplateWrapper, items: SectionItems) {
        val targets = ScreenTargets()
        shared.images.use(
            ImageOwner.OfSession(token, SessionImagePart.Screen),
            appPackage = service.packageName,
            write = { use -> writerOf(targets, use, items).screenJson(wrapper) },
            deliver = { json ->
                screenTargets = targets
                NativeEntry.templatedAppScreen(token.host.id, token.value, json)
            },
        )
    }

    private fun writerOf(targets: ScreenTargets, use: ImageUse, items: SectionItems = SectionItems(emptyMap())) =
        TemplatedAppJsonWriter(TemplatedAppJsonContext(ids, targets, use, texts, calls.done, items))

    override fun startCarApp(intent: Intent) {
        val kind = TemplatedAppStartKind.of(intent, service)
        calls.post { shared.starts.ask(token, kind, intent) }
    }

    override fun finish() = NativeEntry.templatedAppFinished(token.host.id, token.value)

    override fun showToast(text: String, long: Boolean) = notices.showToast(text, long)

    override fun setSurfaceCallback(callback: SurfaceCallbackProxy?) = map.setCallback(callback)

    override fun showAlert(alert: Alert) = notices.showAlert(alert)

    override fun dismissAlert(id: Int) = notices.end(id, AlertEnd.DismissedByApp)

    override fun startNavigation() {
        info("${service.packageName} started navigating")
        NativeEntry.templatedAppNavigationStarted(token.host.id, token.value)
    }

    override fun endNavigation() {
        info("${service.packageName} ended navigating")
        shared.images.release(ImageOwner.OfSession(token, SessionImagePart.Trip))
        NativeEntry.templatedAppNavigationEnded(token.host.id, token.value)
    }

    override fun updateTrip(trip: Trip) =
        shared.images.use(
            ImageOwner.OfSession(token, SessionImagePart.Trip),
            appPackage = service.packageName,
            write = { use -> writerOf(ScreenTargets(), use).tripJson(trip) },
            deliver = { json -> NativeEntry.templatedAppTrip(token.host.id, token.value, json) },
        )

    override fun updateSuggestions(suggestions: List<Suggestion>) = notices.updateSuggestions(suggestions)

    fun tap(target: TargetId) = (screenTargets.taps[target] ?: notices.tapOf(target))?.tap()

    fun toggle(target: TargetId, checked: Boolean) = screenTargets.toggles[target]?.toggle(checked)

    fun selectTab(contentId: String) = screenTargets.tabs?.sendTabSelected(contentId, calls.done)

    fun changeSearchText(text: String) = screenTargets.search?.sendSearchTextChanged(text, calls.done)

    fun submitSearch(text: String) = screenTargets.search?.sendSearchSubmitted(text, calls.done)

    fun submitSignIn(text: String) = screenTargets.signIn?.sendInputSubmitted(text, calls.done)

    fun dialDigit(key: Char) {
        val keypad = screenTargets.keypad ?: return
        val code = requireNotNull(KeypadKeySpelling.of(key)) { "The host dialed the unknown key $key" }.code
        keypad.sendKeyDown(code, calls.done)
        keypad.sendKeyUp(code, calls.done)
    }

    fun changePhoneNumber(number: String) = screenTargets.phoneNumber?.sendInputTextChanged(number, calls.done)

    fun changePanMode(panning: Boolean) = screenTargets.panMode?.sendPanModeChanged(panning, calls.done)

    fun refreshContent() = screenTargets.contentRefresh?.sendContentRefreshRequested(calls.done)

    fun back() = hosted?.manager?.pressBack(calls.replied("onBackPressed"))

    fun dismissAlertByUser(id: Int) = notices.end(id, AlertEnd.DismissedByUser)

    fun scheduleToastEnd(millis: Long) = notices.scheduleToastEnd(millis)

    fun changeVisibleArea(area: Rect) = map.changeArea(area)

    fun showMap(surface: Surface, width: Int, height: Int, dpi: Int) = map.show(surface, width, height, dpi)

    fun hideMap() = map.hide()

    fun scrollMap(distanceX: Double, distanceY: Double) = map.scroll(distanceX, distanceY)

    fun flingMap(velocityX: Double, velocityY: Double) = map.fling(velocityX, velocityY)

    fun scaleMap(focusX: Double, focusY: Double, factor: Double) = map.scale(focusX, focusY, factor)

    fun clickMap(x: Double, y: Double) = map.click(x, y)

    companion object {
        fun uidOf(context: Context, service: ComponentName) =
            AppUid(context.packageManager.getPackageUid(service.packageName, PackageManager.PackageInfoFlags.of(0)))
    }
}
