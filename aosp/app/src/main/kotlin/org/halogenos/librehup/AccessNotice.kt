// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.graphics.drawable.Icon
import android.net.Uri
import android.provider.Settings

object AccessNotice {
    private const val CHANNEL_ID = "vehicle-requests"
    private const val NOTIFICATION_ID = 2
    private const val OPEN_LISTENER_SETTINGS = 0
    private const val OPEN_APP_INFO = 1
    private val FILE_INSTALLS = setOf(
        PackageInstaller.PACKAGE_SOURCE_LOCAL_FILE,
        PackageInstaller.PACKAGE_SOURCE_DOWNLOADED_FILE,
    )

    @JvmStatic
    fun post(context: Context, channelName: String, title: String, body: String, appInfo: String) {
        val notifications = context.getSystemService(NotificationManager::class.java)
        notifications.createNotificationChannel(
            NotificationChannel(CHANNEL_ID, channelName, NotificationManager.IMPORTANCE_DEFAULT)
        )
        val listener = ComponentName(context, SessionAccessListener::class.java)
        val listenerSettings = Intent(Settings.ACTION_NOTIFICATION_LISTENER_DETAIL_SETTINGS)
            .putExtra(Settings.EXTRA_NOTIFICATION_LISTENER_COMPONENT_NAME, listener.flattenToString())
        val notice = Notification.Builder(context, CHANNEL_ID)
            .setSmallIcon(R.drawable.connection_notification)
            .setContentTitle(title)
            .setContentText(body)
            .setContentIntent(context.opening(listenerSettings, OPEN_LISTENER_SETTINGS))
            .setAutoCancel(true)
        if (context.installedFromFile) {
            val details = Intent(
                Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                Uri.fromParts("package", context.packageName, null),
            )
            val icon = Icon.createWithResource(context, R.drawable.connection_notification)
            notice.addAction(
                Notification.Action.Builder(icon, appInfo, context.opening(details, OPEN_APP_INFO)).build()
            )
        }
        notifications.notify(NOTIFICATION_ID, notice.build())
    }

    fun cancel(context: Context) {
        context.getSystemService(NotificationManager::class.java).cancel(NOTIFICATION_ID)
    }

    private val Context.installedFromFile: Boolean
        get() = packageManager.getInstallSourceInfo(packageName).packageSource in FILE_INSTALLS

    private fun Context.opening(intent: Intent, requestCode: Int): PendingIntent =
        PendingIntent.getActivity(this, requestCode, intent, PendingIntent.FLAG_IMMUTABLE)
}
