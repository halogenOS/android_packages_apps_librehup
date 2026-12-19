// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.app.ForegroundServiceStartNotAllowedException
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.os.IBinder

class ProjectionService : Service() {
    override fun onBind(intent: Intent): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val channelName = intent?.getStringExtra(EXTRA_CHANNEL_NAME)
        val title = intent?.getStringExtra(EXTRA_TITLE)
        val types = intent?.extras?.takeIf { it.containsKey(EXTRA_TYPES) }?.getInt(EXTRA_TYPES)
        if (channelName == null || title == null || types == null) {
            NativeEntry.serviceStartFailed(null)
            return START_NOT_STICKY
        }
        try {
            getSystemService(NotificationManager::class.java).run {
                deleteNotificationChannel(REPLACED_CHANNEL_ID)
                createNotificationChannel(
                    NotificationChannel(CHANNEL_ID, channelName, NotificationManager.IMPORTANCE_LOW)
                )
            }
            startForeground(NOTIFICATION_ID, notification(title), types)
        } catch (failure: Throwable) {
            NativeEntry.serviceStartFailed(failure)
            return START_NOT_STICKY
        }
        NativeEntry.serviceStarted()
        return START_NOT_STICKY
    }

    private fun notification(title: String): Notification {
        val open = Intent.makeMainActivity(ComponentName(this, MainActivity::class.java))
        val contentIntent = PendingIntent.getActivity(this, 0, open, PendingIntent.FLAG_IMMUTABLE)
        return Notification.Builder(this, CHANNEL_ID)
            .setSmallIcon(R.drawable.connection_notification)
            .setContentTitle(title)
            .setContentIntent(contentIntent)
            .setOngoing(true)
            .build()
    }

    companion object {
        private const val CHANNEL_ID = "connection"
        private const val REPLACED_CHANNEL_ID = "projection"
        private const val NOTIFICATION_ID = 1
        private const val EXTRA_CHANNEL_NAME = "org.halogenos.librehup.NOTIFICATION_CHANNEL_NAME"
        private const val EXTRA_TITLE = "org.halogenos.librehup.NOTIFICATION_TITLE"
        private const val EXTRA_TYPES = "org.halogenos.librehup.FOREGROUND_SERVICE_TYPES"

        @JvmStatic
        fun start(context: Context, channelName: String, title: String, types: Int): Boolean {
            val intent = Intent(context, ProjectionService::class.java)
                .putExtra(EXTRA_CHANNEL_NAME, channelName)
                .putExtra(EXTRA_TITLE, title)
                .putExtra(EXTRA_TYPES, types)
            return try {
                context.startForegroundService(intent)
                true
            } catch (_: ForegroundServiceStartNotAllowedException) {
                false
            }
        }

        @JvmStatic
        fun stop(context: Context) {
            context.stopService(Intent(context, ProjectionService::class.java))
        }
    }
}
