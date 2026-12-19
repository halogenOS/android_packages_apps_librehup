// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.content.Context
import android.media.AudioFormat
import android.media.AudioManager
import android.media.MediaRoute2Info
import android.media.audiopolicy.AudioMix
import android.media.audiopolicy.AudioPolicy
import android.os.ParcelFileDescriptor
import java.util.concurrent.Executor

internal class DirectOutputs(
    context: Context,
    registration: Long,
    deviceName: String,
    usages: IntArray,
    format: AudioFormat,
) {
    private val audioManager = context.getSystemService(AudioManager::class.java)
    private val policy = AudioPolicy.Builder(context)
        .addMix(otherAppsMix(deviceName, usages, format))
        .setAppSinkStreamCallback(Executor(Runnable::run), RingsToNative(registration))
        .build()

    fun register(): Boolean = audioManager.registerAudioPolicy(policy) == AudioManager.SUCCESS

    fun unregister() = audioManager.unregisterAudioPolicy(policy)
}

private class RingsToNative(private val registration: Long) : AudioPolicy.AppSinkStreamCallback {
    override fun onAppSinkStreamOpened(
        uid: Int,
        streamId: Int,
        ring: ParcelFileDescriptor,
    ) = DirectOutputsNative.appSinkStreamOpened(registration, streamId, ring.detachFd())

    override fun onAppSinkStreamClosed(streamId: Int) =
        DirectOutputsNative.appSinkStreamClosed(registration, streamId)
}

private object DirectOutputsNative {
    external fun appSinkStreamOpened(registration: Long, streamId: Int, ring: Int)

    external fun appSinkStreamClosed(registration: Long, streamId: Int)
}

private fun otherAppsMix(deviceName: String, usages: IntArray, format: AudioFormat): AudioMix =
    AudioMix.Builder(OtherAppsAudio(usages).mixingRule)
        .setFormat(format)
        .setRouteFlags(AudioMix.ROUTE_FLAG_LOOP_BACK)
        .setPerAppDirectOutputs(true)
        .setAppSinkDevice(deviceName, MediaRoute2Info.TYPE_REMOTE_CAR)
        .build()
