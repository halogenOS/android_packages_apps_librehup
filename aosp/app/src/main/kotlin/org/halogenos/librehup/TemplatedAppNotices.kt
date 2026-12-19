// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.content.Context
import android.content.Intent
import android.os.Bundle

internal enum class AlertEnd(val toldToHost: Boolean) {
    TimedOut(toldToHost = true) {
        override fun tell(delegate: AlertCallbackDelegate, done: TemplatedAppReply) =
            delegate.sendCancel(AlertCancelReason.TimedOut, done)
    },
    DismissedByUser(toldToHost = false) {
        override fun tell(delegate: AlertCallbackDelegate, done: TemplatedAppReply) =
            delegate.sendCancel(AlertCancelReason.UserAction, done)
    },
    ActionTapped(toldToHost = true) {
        override fun tell(delegate: AlertCallbackDelegate, done: TemplatedAppReply) = delegate.sendDismiss(done)
    },
    DismissedByApp(toldToHost = true) {
        override fun tell(delegate: AlertCallbackDelegate, done: TemplatedAppReply) = delegate.sendDismiss(done)
    },
    ;

    abstract fun tell(delegate: AlertCallbackDelegate, done: TemplatedAppReply)
}

internal val Alert.timeoutMillis: Long?
    get() = durationMillis.takeUnless { it == Alert.SHOWN_INDEFINITELY }?.also { millis ->
        require(millis > 0) { "The templated app sent an alert that shows for $millis milliseconds" }
    }

private class ShownAlert(val alert: Alert, val targets: ScreenTargets, val timeout: Runnable)

internal class TemplatedAppNotices(
    private val context: Context,
    private val calls: TemplatedAppCalls,
    private val images: TemplatedAppImages,
    private val appPackage: String,
    private val writerOf: (ScreenTargets, ImageUse) -> TemplatedAppJsonWriter,
    private val startCarApp: () -> android.os.IBinder,
) {
    private val token = calls.token
    private var alert: ShownAlert? = null
    private var suggestionTargets = ScreenTargets()
    private val toastEnd = Runnable { NativeEntry.templatedAppToastEnded(token.host.id, token.value) }

    fun tapOf(target: TargetId): Tap? = alert?.targets?.taps?.get(target) ?: suggestionTargets.taps[target]

    fun showToast(text: String, long: Boolean) = NativeEntry.templatedAppToast(token.host.id, token.value, text, long)

    fun scheduleToastEnd(millis: Long) {
        calls.cancel(toastEnd)
        calls.postDelayed(toastEnd, millis)
    }

    fun showAlert(shown: Alert) {
        val targets = ScreenTargets()
        val timeout = Runnable { token.reporting { end(shown.id, AlertEnd.TimedOut) } }
        images.use(
            ImageOwner.OfSession(token, SessionImagePart.Alert),
            appPackage = appPackage,
            write = { use -> writerOf(targets, use).alertJson(shown) },
            deliver = { json ->
                targets.taps.replaceAll { _, tap ->
                    Tap {
                        tap.tap()
                        end(shown.id, AlertEnd.ActionTapped)
                    }
                }
                alert?.let { calls.cancel(it.timeout) }
                alert = ShownAlert(shown, targets, timeout)
                NativeEntry.templatedAppAlert(token.host.id, token.value, json)
                shown.timeoutMillis?.let { millis -> calls.postDelayed(timeout, millis) }
            },
        )
    }

    fun end(id: Int, how: AlertEnd) {
        val shown = alert?.takeIf { it.alert.id == id } ?: return
        alert = null
        calls.cancel(shown.timeout)
        images.release(ImageOwner.OfSession(token, SessionImagePart.Alert))
        if (how.toldToHost) NativeEntry.templatedAppAlertDismissed(token.host.id, token.value, id)
        shown.alert.callbackDelegate?.let { how.tell(it, calls.done) }
    }

    fun updateSuggestions(suggestions: List<Suggestion>) {
        val targets = ScreenTargets()
        images.use(
            ImageOwner.OfSession(token, SessionImagePart.Suggestions),
            appPackage = appPackage,
            write = { use -> writerOf(targets, use).suggestionsJson(suggestions) { suggestion -> Tap { open(suggestion) } } },
            deliver = { json ->
                suggestionTargets = targets
                NativeEntry.templatedAppSuggestions(token.host.id, token.value, json)
            },
        )
    }

    fun close() {
        alert?.let { calls.cancel(it.timeout) }
        alert = null
        suggestionTargets = ScreenTargets()
        calls.cancel(toastEnd)
    }

    private fun open(suggestion: Suggestion) {
        val starter = Bundle().apply { putBinder(TemplatedAppProtocol.START_CAR_APP_BINDER_EXTRA, startCarApp()) }
        suggestion.action?.send(context, 0, Intent().putExtras(starter))
    }
}
