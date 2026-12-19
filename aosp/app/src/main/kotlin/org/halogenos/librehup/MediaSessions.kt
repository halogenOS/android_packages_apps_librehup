// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.content.ComponentName
import android.content.Context
import android.media.AudioManager
import android.media.MediaMetadata
import android.media.session.MediaController
import android.media.session.MediaSession
import android.media.session.MediaSessionManager
import android.media.session.PlaybackState
import android.os.Handler
import android.os.HandlerThread
import android.view.KeyEvent

internal class MediaSessions(
    context: Context,
    private val apps: HostedApps,
    private val access: SessionAccess,
    follower: Long,
) {
    private val context = context.applicationContext
    private val follower = FollowerId(follower)
    private val manager = this.context.getSystemService(MediaSessionManager::class.java)
    private val listener = when (access) {
        SessionAccess.NotificationListener -> ComponentName(this.context, SessionAccessListener::class.java)
        SessionAccess.MediaContentControl, SessionAccess.Unavailable -> null
    }
    private val thread = HandlerThread("media-sessions").apply { start() }
    private val calls = Handler(thread.looper)
    private val sessions = mutableMapOf<SessionId, FollowedSession>()
    private val handedBy = mutableMapOf<BindingId, MediaSession.Token>()
    private var lastSession = SessionId(0)
    private var listening = false
    private var closed = false
    private val activeSessionsChanged = MediaSessionManager.OnActiveSessionsChangedListener { controllers ->
        list(controllers.orEmpty())
    }

    init {
        try {
            if (access != SessionAccess.Unavailable) calls.post(::listen)
            apps.followHandedSessions(this)
        } catch (failure: Throwable) {
            thread.quit()
            throw failure
        }
    }

    fun control(session: Long, control: MediaControl) {
        calls.post {
            val followed = sessions[SessionId(session)]
            if (followed == null) {
                warn("ignoring ${control.name} for unknown media session id=$session")
                return@post
            }
            info("sending ${control.name} to media session id=$session pkg=${followed.packageName}")
            reporting("cannot send ${control.name} to a media session") { control.sendTo(followed.controller) }
        }
    }

    fun handed(binding: BindingId, handed: HandedSession?) {
        calls.post { follow(binding, handed) }
    }

    fun close() {
        apps.stopFollowingHandedSessions(this)
        calls.post {
            closed = true
            if (listening) manager.removeOnActiveSessionsChangedListener(activeSessionsChanged)
            sessions.values.forEach(FollowedSession::stop)
            sessions.clear()
            handedBy.clear()
        }
        thread.quitSafely()
    }

    private fun listen() {
        if (closed) return
        reporting("cannot list the media sessions of the device, following only sessions handed over") {
            manager.addOnActiveSessionsChangedListener(activeSessionsChanged, listener, calls)
            listening = true
            val initial = manager.getActiveSessions(listener)
            info("listening for media sessions with ${access.name} (initial=${initial.size})")
            list(initial)
        }
    }

    private fun list(controllers: List<MediaController>) {
        if (closed) return
        val listed = controllers.mapNotNullTo(mutableSetOf()) { controller ->
            (followed(controller.sessionToken) ?: reporting("cannot follow a listed media session") {
                start(controller, controller.packageName)
            })?.token
        }
        sessions.values.forEach { it.listed = it.token in listed }
        releaseUnused()
    }

    private fun follow(binding: BindingId, handed: HandedSession?) {
        if (closed) return
        val session = handed?.let {
            followed(it.token) ?: reporting("cannot follow a handed media session") {
                start(MediaController(context, it.token), it.packageName)
            }
        }
        if (session == null) {
            handedBy.remove(binding) ?: return
            reporting("cannot withdraw a handed media session") {
                NativeEntry.hostedAppSessionWithdrawn(binding.value, follower.value)
            }
        } else {
            handedBy[binding] = session.token
            reporting("cannot hand a media session over") {
                NativeEntry.hostedAppSessionHanded(binding.value, follower.value, session.id.value)
            }
        }
        releaseUnused()
    }

    private fun followed(token: MediaSession.Token): FollowedSession? = sessions.values.find { it.token == token }

    private fun start(controller: MediaController, packageName: String): FollowedSession {
        val tag: String = requireNotNull(controller.tag) { "the media session has no tag" }
        val session = FollowedSession(nextSession(), packageName, controller)
        controller.registerCallback(session, calls)
        try {
            NativeEntry.mediaSessionFollowed(context, follower.value, session.id.value, packageName, tag)
        } catch (failure: Exception) {
            session.stop()
            throw failure
        }
        val metadata: MediaMetadata?
        val playbackState: PlaybackState?
        try {
            metadata = controller.metadata
            playbackState = controller.playbackState
            NativeEntry.mediaSessionMetadataChanged(follower.value, session.id.value, metadata)
            NativeEntry.mediaSessionPlaybackChanged(follower.value, session.id.value, playbackState)
        } catch (failure: Exception) {
            session.stop()
            reporting("cannot end a media session") { NativeEntry.mediaSessionEnded(follower.value, session.id.value) }
            throw failure
        }
        sessions[session.id] = session
        val actionsHex = playbackState?.actions?.let { "0x${java.lang.Long.toHexString(it)}" } ?: "none"
        info(
            "following media session id=${session.id.value} pkg=$packageName " +
                "state=${playbackState?.state} actions=$actionsHex hasMetadata=${metadata != null}",
        )
        return session
    }

    private fun releaseUnused() {
        val handed = handedBy.values.toSet()
        sessions.values.filter { !it.listed && it.token !in handed }.forEach(::end)
    }

    private fun end(session: FollowedSession) {
        sessions.remove(session.id)
        session.stop()
        reporting("cannot end a media session") { NativeEntry.mediaSessionEnded(follower.value, session.id.value) }
    }

    private fun nextSession(): SessionId = SessionId(Math.addExact(lastSession.value, 1)).also { lastSession = it }

    private inner class FollowedSession(
        val id: SessionId,
        val packageName: String,
        val controller: MediaController,
    ) : MediaController.Callback() {
        val token: MediaSession.Token = controller.sessionToken
        var listed = false

        fun stop() {
            reporting("cannot stop following a media session") { controller.unregisterCallback(this) }
        }

        override fun onMetadataChanged(metadata: MediaMetadata?) = whileFollowed {
            NativeEntry.mediaSessionMetadataChanged(follower.value, id.value, metadata)
        }

        override fun onPlaybackStateChanged(state: PlaybackState?) = whileFollowed {
            NativeEntry.mediaSessionPlaybackChanged(follower.value, id.value, state)
        }

        override fun onSessionDestroyed() = whileFollowed { end(this) }

        private inline fun whileFollowed(call: () -> Unit) {
            if (!closed && sessions[id] === this) reporting("cannot pass on a change of a media session") { call() }
        }
    }

    companion object {
        @JvmStatic
        fun dispatchMediaKey(context: Context, control: MediaControl) {
            val audio = context.applicationContext.getSystemService(AudioManager::class.java)
            for (action in intArrayOf(KeyEvent.ACTION_DOWN, KeyEvent.ACTION_UP)) {
                audio.dispatchMediaKeyEvent(KeyEvent(action, control.keyCode))
            }
        }
    }
}

internal data class HandedSession(val token: MediaSession.Token, val packageName: String)

internal enum class SessionAccess {
    MediaContentControl,
    NotificationListener,
    Unavailable,
}

internal enum class MediaControl(
    val keyCode: Int,
    private val send: MediaController.() -> Unit,
) {
    Play(KeyEvent.KEYCODE_MEDIA_PLAY, { transportControls.play() }),
    Pause(KeyEvent.KEYCODE_MEDIA_PAUSE, { transportControls.pause() }),
    PlayPause(KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE, {
        if (playbackState?.state == PlaybackState.STATE_PLAYING) transportControls.pause() else transportControls.play()
    }),
    SkipToNext(KeyEvent.KEYCODE_MEDIA_NEXT, { transportControls.skipToNext() }),
    SkipToPrevious(KeyEvent.KEYCODE_MEDIA_PREVIOUS, { transportControls.skipToPrevious() }),
    FastForward(KeyEvent.KEYCODE_MEDIA_FAST_FORWARD, { transportControls.fastForward() }),
    Rewind(KeyEvent.KEYCODE_MEDIA_REWIND, { transportControls.rewind() }),
    ;

    fun sendTo(controller: MediaController) = controller.send()
}

@JvmInline
private value class FollowerId(val value: Long)

@JvmInline
private value class SessionId(val value: Long)

private inline fun <T> MediaSessions.reporting(message: String, call: () -> T): T? =
    try {
        call()
    } catch (failure: Exception) {
        warn(message, failure)
        null
    }
