// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.content.Context
import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioManager
import android.media.AudioPlaybackConfiguration
import android.media.AudioRecord
import android.media.audiopolicy.AudioMix
import android.media.audiopolicy.AudioMixingRule
import android.media.audiopolicy.AudioPolicy
import android.os.Handler
import android.os.Looper
import android.os.Process

internal class AudioReroute(
    context: Context,
    registration: Long,
    usages: IntArray,
    sampleRate: Int,
    encoding: Int,
    channelMask: Int,
) {
    private val audioManager = context.getSystemService(AudioManager::class.java)
    private val otherApps = OtherAppsAudio(usages)
    private val mix = AudioMix.Builder(otherApps.mixingRule)
        .setFormat(
            AudioFormat.Builder()
                .setSampleRate(sampleRate)
                .setEncoding(encoding)
                .setChannelMask(channelMask)
                .build(),
        )
        .setRouteFlags(AudioMix.ROUTE_FLAG_LOOP_BACK)
        .build()
    private val policy = AudioPolicy.Builder(context).addMix(mix).build()
    private val playback = OtherAppsPlaybackToNative(registration, otherApps)
    private val handler = Handler(Looper.getMainLooper())
    private val reportCurrentPlayback = Runnable {
        playback.report(audioManager.activePlaybackConfigurations)
    }

    fun register(): Boolean {
        if (audioManager.registerAudioPolicy(policy) != AudioManager.SUCCESS) {
            return false
        }
        return try {
            audioManager.registerAudioPlaybackCallback(playback, handler)
            handler.post(reportCurrentPlayback).also { posted -> if (!posted) unregister() }
        } catch (failure: RuntimeException) {
            unregister()
            throw failure
        }
    }

    fun recordSink(): AudioRecord? = policy.createAudioRecordSink(mix)

    fun unregister() {
        handler.removeCallbacks(reportCurrentPlayback)
        try {
            audioManager.unregisterAudioPlaybackCallback(playback)
        } finally {
            audioManager.unregisterAudioPolicy(policy)
        }
    }
}

private class OtherAppsPlaybackToNative(
    private val registration: Long,
    private val otherApps: OtherAppsAudio,
) : AudioManager.AudioPlaybackCallback() {
    override fun onPlaybackConfigChanged(configs: List<AudioPlaybackConfiguration>) =
        report(configs)

    fun report(configs: List<AudioPlaybackConfiguration>) =
        AudioRerouteNative.otherAppsPlaybackChanged(
            registration,
            configs.any(otherApps::isPlayedBy),
        )
}

private object AudioRerouteNative {
    external fun otherAppsPlaybackChanged(registration: Long, playing: Boolean)
}

internal class OtherAppsAudio(private val usages: IntArray) {
    private val ownUid = Process.myUid()

    val mixingRule: AudioMixingRule = AudioMixingRule.Builder().apply {
        usages.forEach { usage ->
            addMixRule(
                AudioMixingRule.RULE_MATCH_ATTRIBUTE_USAGE,
                AudioAttributes.Builder().setUsage(usage).build(),
            )
        }
        excludeMixRule(AudioMixingRule.RULE_MATCH_UID, ownUid)
    }.build()

    fun isPlayedBy(player: AudioPlaybackConfiguration): Boolean =
        player.isActive &&
            player.clientUid != ownUid &&
            player.audioAttributes.systemUsage in usages
}
