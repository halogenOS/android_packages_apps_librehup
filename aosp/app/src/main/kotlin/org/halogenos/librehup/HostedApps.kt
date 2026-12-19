// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.content.BroadcastReceiver
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.ServiceConnection
import android.content.pm.PackageManager
import android.media.session.MediaSession
import android.os.Binder
import android.os.Handler
import android.os.HandlerThread
import android.os.IBinder
import java.util.concurrent.Executor
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.random.Random
import org.halogenos.librehup.projected.contract.IProjectedApp
import org.halogenos.librehup.projected.contract.IProjectedAppHost
import org.halogenos.librehup.projected.contract.ITrackCollector
import org.halogenos.librehup.projected.contract.TextFieldParcel
import org.halogenos.librehup.projected.contract.TrackParcel

internal class HostedApps(private val context: Context) {
    private val thread = HandlerThread("hosted-apps").apply { start() }
    private val calls = Handler(thread.looper)
    private val callbacks = Executor { calls.post(it) }
    private val bindings = mutableMapOf<BindingId, Binding>()
    private val handedSessions = mutableMapOf<BindingId, HandedSession>()
    private var handedSessionsFollower: MediaSessions? = null
    private val packagesChanged = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            intent.data?.schemeSpecificPart?.let(NativeEntry::hostedAppsChanged)
        }
    }

    init {
        val changes = IntentFilter().apply {
            addAction(Intent.ACTION_PACKAGE_ADDED)
            addAction(Intent.ACTION_PACKAGE_CHANGED)
            addAction(Intent.ACTION_PACKAGE_REMOVED)
            addDataScheme("package")
        }
        context.registerReceiver(packagesChanged, changes, Context.RECEIVER_NOT_EXPORTED)
    }

    fun listApps() {
        val services = context.packageManager.queryIntentServices(
            Intent(IProjectedApp.ACTION),
            PackageManager.ResolveInfoFlags.of(PackageManager.GET_META_DATA.toLong()),
        )
        NativeEntry.hostedAppsListed(services.map { it.serviceInfo }.toTypedArray(), context.packageManager)
    }

    fun bind(binding: Long, packageName: String, className: String, pauseMillis: Long) {
        calls.post {
            val id = BindingId(binding)
            bindings[id] = Binding(id, ComponentName(packageName, className), pauseMillis)
        }
    }

    fun attach(binding: Long) {
        calls.post { bindings[BindingId(binding)]?.attach() }
    }

    fun controlMedia(binding: Long, action: Byte) {
        onApp(BindingId(binding)) { app, _ -> app.controlMedia(action) }
    }

    fun unbind(binding: Long) {
        calls.post {
            val id = BindingId(binding)
            bindings.remove(id)?.end()
            handedSessions.remove(id)?.let { handedSessionsFollower?.handed(id, null) }
        }
    }

    fun followHandedSessions(follower: MediaSessions) {
        calls.post {
            handedSessionsFollower = follower
            handedSessions.forEach { (binding, handed) -> follower.handed(binding, handed) }
        }
    }

    fun stopFollowingHandedSessions(follower: MediaSessions) {
        calls.post { if (handedSessionsFollower === follower) handedSessionsFollower = null }
    }

    fun sessionHanded(binding: BindingId, token: MediaSession.Token?) {
        calls.post {
            val bound = bindings[binding] ?: return@post
            val handed = token?.let { HandedSession(it, bound.packageName) }
            if (handed == null) handedSessions.remove(binding) else handedSessions[binding] = handed
            handedSessionsFollower?.handed(binding, handed)
        }
    }

    fun onApp(binding: BindingId, call: (IProjectedApp, Caller) -> Unit) {
        calls.post { bindings[binding]?.onApp(call) }
    }

    fun close() {
        context.unregisterReceiver(packagesChanged)
        calls.post {
            bindings.values.forEach(Binding::end)
            bindings.clear()
            handedSessions.clear()
        }
        thread.quitSafely()
    }

    private inner class Binding(
        val id: BindingId,
        private val component: ComponentName,
        pauseMillis: Long,
    ) : ServiceConnection {
        val packageName: String get() = component.packageName
        private val appCalls = Executors.newSingleThreadExecutor()
        private val ended = AtomicBoolean(false)
        private var requested = false
        private lateinit var caller: Caller
        private lateinit var app: IProjectedApp
        private val start = Runnable(::request).also { calls.postDelayed(it, Random.nextLong(pauseMillis + 1)) }

        private fun request() {
            val uid = id.calling {
                context.packageManager.getPackageUid(component.packageName, PackageManager.PackageInfoFlags.of(0))
            }.getOrElse { return }
            caller = Caller(AppUid(uid), ended)
            val bound = id.calling {
                context.bindService(
                    Intent(IProjectedApp.ACTION).setComponent(component),
                    Context.BindServiceFlags.of(Context.BIND_AUTO_CREATE.toLong()),
                    callbacks,
                    this,
                )
            }.getOrElse { return }
            requested = true
            if (!bound) NativeEntry.hostedAppBindDenied(id.value)
        }

        fun attach() {
            val app = app
            val caller = caller
            appCalls.execute {
                id.calling { app.attach(Host(id, caller, this@HostedApps)) }.getOrElse { return@execute }
                val flow = id.calling(app::currentTrack).getOrElse { return@execute }
                NativeEntry.hostedAppAttached(id.value, flow != null)
                flow?.let { id.calling { it.collect(Collector(id, caller)) } }
            }
        }

        fun onApp(call: (IProjectedApp, Caller) -> Unit) {
            val app = app
            val caller = caller
            appCalls.execute { id.calling { call(app, caller) } }
        }

        fun end() {
            ended.set(true)
            calls.removeCallbacks(start)
            appCalls.shutdownNow()
            if (requested) context.unbindService(this)
        }

        override fun onServiceConnected(name: ComponentName, service: IBinder) {
            val app = IProjectedApp.Stub.asInterface(service)
            this.app = app
            appCalls.execute {
                val version = id.calling(app::version).getOrElse { return@execute }
                NativeEntry.hostedAppConnected(id.value, version)
            }
        }

        override fun onServiceDisconnected(name: ComponentName) = NativeEntry.hostedAppDisconnected(id.value)

        override fun onBindingDied(name: ComponentName) = NativeEntry.hostedAppDied(id.value)

        override fun onNullBinding(name: ComponentName) = NativeEntry.hostedAppNoBinder(id.value)
    }
}

@JvmInline
internal value class BindingId(val value: Long)

@JvmInline
internal value class AppUid(val value: Int)

internal inline fun <T> BindingId.calling(call: () -> T): Result<T> =
    try {
        Result.success(call())
    } catch (failure: Exception) {
        NativeEntry.hostedAppCallFailed(value, failure)
        Result.failure(failure)
    }

internal class Caller(private val uid: AppUid, private val ended: AtomicBoolean) {
    fun check() {
        if (ended.get()) throw SecurityException("The app called librehup after its binding ended")
        checkIdentity()
    }

    fun checkIdentity() {
        if (Binder.getCallingUid() != uid.value) throw SecurityException("Only the hosted app may call librehup")
    }

    inline fun <T> checked(call: () -> T): T {
        check()
        return call()
    }
}

private class Host(
    private val binding: BindingId,
    private val caller: Caller,
    private val apps: HostedApps,
) : IProjectedAppHost.Stub() {
    override fun setHandlesBack(window: Int, handles: Boolean) = caller.checked {
        NativeEntry.hostedAppHandlesBack(binding.value, window, handles)
    }

    override fun setPassthrough(window: Int, passthrough: Boolean) = caller.checked {
        NativeEntry.hostedAppPassthrough(binding.value, window, passthrough)
    }

    override fun setCardSize(window: Int, width: Float, height: Float) = caller.checked {
        NativeEntry.hostedAppCardSize(binding.value, window, width, height)
    }

    override fun openApp(app: String) = caller.checked {
        NativeEntry.hostedAppOpenApp(binding.value, app)
    }

    override fun showLauncher() = caller.checked {
        NativeEntry.hostedAppShowLauncher(binding.value)
    }

    override fun cardsChanged(names: Array<String>) = caller.checked {
        NativeEntry.hostedAppCards(binding.value, names)
    }

    override fun openPage(window: Int, page: String) = caller.checked {
        NativeEntry.hostedAppOpenPage(binding.value, window, page)
    }

    override fun requestClose(window: Int) = caller.checked {
        NativeEntry.hostedAppRequestClose(binding.value, window)
    }

    override fun setMediaSession(session: MediaSession.Token?) = caller.checked {
        apps.sessionHanded(binding, session)
    }

    override fun setTextField(window: Int, field: TextFieldParcel?) = caller.checked {
        NativeEntry.hostedAppTextField(binding.value, window, field)
    }
}

private class Collector(private val binding: BindingId, private val caller: Caller) : ITrackCollector.Stub() {
    override fun emit(track: TrackParcel) {
        caller.check()
        NativeEntry.hostedAppTrack(binding.value, track)
    }
}
