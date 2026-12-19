// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.os.SharedMemory
import java.util.concurrent.ConcurrentHashMap
import org.halogenos.librehup.projected.contract.AudioCapabilitiesParcel
import org.halogenos.librehup.projected.contract.AudioFormatParcel
import org.halogenos.librehup.projected.contract.AudioOpenResultKindCode
import org.halogenos.librehup.projected.contract.AudioOpenResultParcel
import org.halogenos.librehup.projected.contract.AudioRefusalCode
import org.halogenos.librehup.projected.contract.AudioStreamParcel
import org.halogenos.librehup.projected.contract.IAudioChannel
import org.halogenos.librehup.projected.contract.IAudioStream
import org.halogenos.librehup.projected.contract.IRingCollector
import org.halogenos.librehup.projected.contract.IRingFlow

internal sealed interface StreamOpening {
    class Opened(val stream: Long, val memoryBytes: Int) : StreamOpening

    class Refused(val code: Byte) : StreamOpening
}

internal class HostedAppsAudio(private val apps: HostedApps) {
    private val channels = ConcurrentHashMap<BindingId, AudioChannel>()

    fun offerAudio(binding: Long, capabilities: AudioCapabilitiesParcel) {
        val id = BindingId(binding)
        apps.onApp(id) { app, caller ->
            val channel = AudioChannel(id, caller)
            channels.put(id, channel)?.close()
            app.offerAudio(channel, capabilities)
        }
    }

    fun setAudioFocus(binding: Long, focus: Byte) {
        apps.onApp(BindingId(binding)) { app, _ -> app.setAudioFocus(focus) }
    }

    fun withdrawAudio(binding: Long) {
        val id = BindingId(binding)
        apps.onApp(id) { app, _ ->
            channels.remove(id)?.close()
            app.withdrawAudio()
        }
    }

    fun emitRing(binding: Long, stream: Long, memoryBytes: Int) {
        val id = BindingId(binding)
        apps.onApp(id) { _, _ -> channels[id]?.emitRing(StreamId(stream), memoryBytes) }
    }
}

@JvmInline
internal value class StreamId(val value: Long)

internal class AudioChannel(private val binding: BindingId, private val caller: Caller) : IAudioChannel.Stub() {
    @Volatile
    private var stream: AudioStream? = null

    @Volatile
    private var closed = false

    fun close() {
        closed = true
    }

    override fun open(format: AudioFormatParcel, canBackground: Boolean): AudioOpenResultParcel = caller.checked {
        if (closed) return@checked refused(AudioRefusalCode.GONE)
        when (val opening = NativeEntry.hostedAudioOpen(binding.value, format, canBackground)) {
            is StreamOpening.Opened -> binding.calling { opened(StreamId(opening.stream), opening.memoryBytes) }
                .getOrElse { refused(AudioRefusalCode.GONE) }
            is StreamOpening.Refused -> refused(opening.code)
        }
    }

    fun emitRing(stream: StreamId, memoryBytes: Int) {
        this.stream?.takeIf { it.id == stream }?.emitRing(memoryBytes)
    }

    private fun opened(id: StreamId, memoryBytes: Int): AudioOpenResultParcel {
        val stream = AudioStream(id, caller)
        val memory = ring(id, memoryBytes)
        this.stream = stream
        return AudioOpenResultParcel().apply {
            kind = AudioOpenResultKindCode.OPENED
            opened = AudioStreamParcel().also {
                it.stream = stream
                it.memory = memory
            }
        }
    }

    private fun refused(code: Byte) = AudioOpenResultParcel().apply {
        kind = AudioOpenResultKindCode.REFUSED
        refused = code
    }
}

private class AudioStream(val id: StreamId, private val caller: Caller) : IAudioStream.Stub() {
    @Volatile
    private var collector: IRingCollector? = null

    private val rings = object : IRingFlow.Stub() {
        override fun collect(collector: IRingCollector) = caller.checked {
            this@AudioStream.collector = collector
            NativeEntry.hostedAudioCollectRings(id.value)
        }
    }

    override fun play() = caller.checked { NativeEntry.hostedAudioPlay(id.value) }

    override fun pause() = caller.checked { NativeEntry.hostedAudioPause(id.value) }

    override fun changeFormat(position: Long, format: AudioFormatParcel) =
        caller.checked { NativeEntry.hostedAudioChangeFormat(id.value, position, format) }

    override fun flush(): Long = caller.checked { NativeEntry.hostedAudioFlush(id.value) }

    override fun end(position: Long) = caller.checked { NativeEntry.hostedAudioEnd(id.value, position) }

    override fun close() = caller.checked { NativeEntry.hostedAudioClose(id.value) }

    override fun rings(): IRingFlow = caller.checked { rings }

    fun emitRing(memoryBytes: Int) {
        val collector = collector ?: return
        ring(id, memoryBytes).use(collector::emit)
    }
}

private fun ring(stream: StreamId, memoryBytes: Int): SharedMemory =
    SharedMemory.create(RING_NAME, memoryBytes).also { NativeEntry.hostedAudioMemory(stream.value, it) }

private const val RING_NAME = "librehup audio ring"
