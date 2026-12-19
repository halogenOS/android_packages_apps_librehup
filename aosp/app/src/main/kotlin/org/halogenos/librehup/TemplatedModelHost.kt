// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.app.PendingIntent
import android.view.Surface

internal data class AppInfo(val minCarAppApiLevel: Int, val latestCarAppApiLevel: Int) {
    companion object : TemplatedProtocolClass<AppInfo>("androidx.car.app.AppInfo") {
        private const val UNKNOWN_LEVEL = 0

        override fun TemplatedFields.read() =
            AppInfo(
                minCarAppApiLevel = int("mMinCarAppApiLevel", absent = UNKNOWN_LEVEL),
                latestCarAppApiLevel = int("mLatestCarAppApiLevel", absent = UNKNOWN_LEVEL),
            )
    }
}

internal data class FailureResponse(val stackTrace: String?) {
    companion object : TemplatedProtocolClass<FailureResponse>("androidx.car.app.FailureResponse") {
        override fun TemplatedFields.read() = FailureResponse(string("mStackTrace"))
    }
}

internal data class HandshakeInfo(val hostPackageName: String, val hostCarAppApiLevel: Int) {
    fun encoded() =
        encodedObject("androidx.car.app.HandshakeInfo") {
            field("mHostPackageName", encodedString(hostPackageName))
            field("mHostCarAppApiLevel", encodedInt(hostCarAppApiLevel))
        }
}

internal class MapSurface(val surface: Surface, val width: Int, val height: Int, val dpi: Int) {
    fun encoded() =
        encodedObject("androidx.car.app.SurfaceContainer") {
            field("mSurface", encodedParcelable(surface))
            field("mWidth", encodedInt(width))
            field("mHeight", encodedInt(height))
            field("mDpi", encodedInt(dpi))
        }
}

internal data class Alert(
    val id: Int,
    val title: CarText,
    val subtitle: CarText?,
    val icon: CarIcon?,
    val actions: List<Action>,
    val durationMillis: Long,
    val callbackDelegate: AlertCallbackDelegate?,
) {
    companion object : TemplatedProtocolClass<Alert>("androidx.car.app.model.Alert") {
        const val SHOWN_INDEFINITELY = Int.MAX_VALUE.toLong()

        override fun TemplatedFields.read() =
            Alert(
                id = int("mId", absent = 0),
                title = obj("mTitle", CarText) ?: CarText.Empty,
                subtitle = obj("mSubtitle", CarText),
                icon = obj("mIcon", CarIcon),
                actions = list("mActions", Action),
                durationMillis = long("mDuration", absent = 0),
                callbackDelegate = obj("mCallbackDelegate", AlertCallbackDelegate),
            )
    }
}

internal data class Suggestion(
    val identifier: String,
    val title: CarText,
    val subtitle: CarText?,
    val icon: CarIcon?,
    val action: PendingIntent?,
) {
    companion object : TemplatedProtocolClass<Suggestion>("androidx.car.app.suggestion.model.Suggestion") {
        override fun TemplatedFields.read() =
            Suggestion(
                identifier = string("mIdentifier").orEmpty(),
                title = obj("mTitle", CarText) ?: CarText.Empty,
                subtitle = obj("mSubtitle", CarText),
                icon = obj("mIcon", CarIcon),
                action = parcelable("mAction", PendingIntent::class),
            )
    }
}
