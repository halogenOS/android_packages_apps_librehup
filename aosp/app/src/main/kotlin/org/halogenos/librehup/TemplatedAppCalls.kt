// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.os.Handler
import java.util.concurrent.atomic.AtomicBoolean

@JvmInline
internal value class TemplatedAppsHost(val id: Long)

internal data class SessionToken(val host: TemplatedAppsHost, val value: Long)

internal class TemplatedAppCallFailure(call: String, response: BundledValue?) :
    Exception(response.describedFailureOf(call))

private fun BundledValue?.describedFailureOf(call: String): String {
    val failure = try {
        this?.let(FailureResponse::decode)
    } catch (unreadable: TemplatedBundleUnreadable) {
        return "The templated app failed $call with a failure that does not read: ${unreadable.message}"
    }
    return "The templated app failed $call: ${failure?.stackTrace ?: "without a reason"}"
}

internal inline fun <T> SessionToken.calling(call: () -> T): Result<T> =
    try {
        Result.success(call())
    } catch (failure: Exception) {
        NativeEntry.templatedAppCallFailed(host.id, value, failure)
        Result.failure(failure)
    }

internal inline fun SessionToken.reporting(call: () -> Unit) {
    try {
        call()
    } catch (failure: Exception) {
        NativeEntry.templatedAppCallFailed(host.id, value, failure)
    }
}

internal class TemplatedAppCalls(
    val token: SessionToken,
    private val handler: Handler,
    uid: AppUid,
    private val ended: AtomicBoolean,
) {
    val caller = Caller(uid, ended)

    val done = TemplatedAppReply(
        checkCaller = caller::check,
        onSuccess = {},
        onFailure = { response ->
            NativeEntry.templatedAppCallFailed(
                token.host.id,
                token.value,
                TemplatedAppCallFailure("a call of the host", response),
            )
        },
    )

    val ignored = TemplatedAppReply(
        checkCaller = caller::checkIdentity,
        onSuccess = {},
        onFailure = {},
    )

    fun post(call: () -> Unit) {
        if (!handler.post { if (!ended.get()) token.reporting(call) }) {
            warn("The templated apps closed before a call of ${token.value} ran")
        }
    }

    fun postDelayed(call: Runnable, millis: Long) {
        if (!handler.postDelayed(call, millis)) warn("The templated apps closed before a timer of ${token.value} ran")
    }

    fun cancel(call: Runnable) = handler.removeCallbacks(call)

    fun replied(call: String, onSuccess: (BundledValue?) -> Unit = {}): TemplatedAppReply =
        replied(call, onSuccess) { failure -> NativeEntry.templatedAppCallFailed(token.host.id, token.value, failure) }

    fun replied(
        call: String,
        onSuccess: (BundledValue?) -> Unit,
        onFailure: (Exception) -> Unit,
    ): TemplatedAppReply =
        TemplatedAppReply(
            checkCaller = caller::check,
            onSuccess = { response ->
                post {
                    try {
                        onSuccess(response)
                    } catch (unusable: Exception) {
                        onFailure(unusable)
                    }
                }
            },
            onFailure = { response -> post { onFailure(TemplatedAppCallFailure(call, response)) } },
        )
}
