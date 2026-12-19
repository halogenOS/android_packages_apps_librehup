// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.content.ComponentName
import android.content.Context
import android.content.Intent

private enum class NavigationScheme(val scheme: String) {
    Geo("geo"),
    GoogleNavigation("google.navigation"),
    ;

    companion object {
        fun names(scheme: String?) = entries.any { it.scheme == scheme }
    }
}

private const val TELEPHONE_SCHEME = "tel"

private val callActions = setOf(Intent.ACTION_DIAL, Intent.ACTION_CALL)

internal enum class TemplatedAppStartKind(private val report: (Long, Long, Long) -> Unit) {
    Navigate(NativeEntry::templatedAppNavigateRequested),
    Call(NativeEntry::templatedAppCallRequested),
    OpenSelf(NativeEntry::templatedAppOpenSelfRequested),
    ;

    fun ask(session: SessionToken, request: StartRequest) = report(session.host.id, session.value, request.value)

    companion object {
        fun of(intent: Intent, service: ComponentName): TemplatedAppStartKind =
            when {
                intent.action == TemplatedAppProtocol.NAVIGATE_ACTION &&
                    NavigationScheme.names(intent.data?.scheme) -> Navigate
                intent.action in callActions && intent.data?.scheme == TELEPHONE_SCHEME -> Call
                intent.component == service -> OpenSelf
                else -> throw SecurityException("A templated app starts only navigation, calls and itself, not $intent")
            }
    }
}

@JvmInline
internal value class StartRequest(val value: Long)

private class PendingStart(val session: SessionToken, val intent: Intent)

internal class TemplatedAppStarts(private val context: Context) {
    private val pending = HashMap<StartRequest, PendingStart>()
    private var last = 0L

    fun ask(session: SessionToken, kind: TemplatedAppStartKind, intent: Intent) {
        val request = StartRequest(++last)
        pending[request] = PendingStart(session, intent)
        kind.ask(session, request)
    }

    fun take(request: StartRequest): Intent? = pending.remove(request)?.intent

    fun refuse(request: StartRequest) {
        pending -= request
    }

    fun dial(request: StartRequest) {
        val start = pending.remove(request) ?: return
        val number = start.intent.data ?: return
        start.session.reporting {
            context.startActivity(Intent(Intent.ACTION_DIAL, number).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        }
    }

    fun forget(session: SessionToken) {
        pending.values.removeAll { it.session == session }
    }
}
