// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent

object CaptureOffer {
    private const val OFFER = "capture-offer"
    private const val OFFER_ID = 0

    @JvmStatic
    fun post(context: Context, channelName: String, title: String, text: String) {
        val notifications = context.getSystemService(NotificationManager::class.java)
        notifications.createNotificationChannel(
            NotificationChannel(OFFER, channelName, NotificationManager.IMPORTANCE_DEFAULT)
        )
        val consent = Intent(context, CaptureConsent::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        val notification = Notification.Builder(context, OFFER)
            .setSmallIcon(android.R.drawable.ic_media_play)
            .setContentTitle(title)
            .setContentText(text)
            .setStyle(Notification.BigTextStyle().bigText(text))
            .setOnlyAlertOnce(true)
            .setContentIntent(PendingIntent.getActivity(context, 0, consent, PendingIntent.FLAG_IMMUTABLE))
            .build()
        notifications.notify(OFFER, OFFER_ID, notification)
    }

    @JvmStatic
    fun remove(context: Context) = context.getSystemService(NotificationManager::class.java).cancel(OFFER, OFFER_ID)
}
