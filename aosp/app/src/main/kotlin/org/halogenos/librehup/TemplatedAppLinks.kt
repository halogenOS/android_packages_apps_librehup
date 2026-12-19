// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.ServiceConnection
import android.os.Binder
import android.os.IBinder
import android.os.Parcel
import android.os.Process
import java.util.concurrent.Executor
import java.util.concurrent.atomic.AtomicBoolean

internal interface TemplatedAppLinkEvents {
    fun connected(templatedApp: IBinder)

    fun disconnected()

    fun bindingDied()

    fun noBinder()
}

internal sealed interface TemplatedAppLink {
    val hostPackage: String

    fun close()
}

internal sealed interface TemplatedAppLinkOpening {
    data class Opened(val link: TemplatedAppLink) : TemplatedAppLinkOpening

    data class Refused(val failure: Exception?) : TemplatedAppLinkOpening
}

internal fun Context.openTemplatedAppLink(
    service: ComponentName,
    callbacks: Executor,
    events: TemplatedAppLinkEvents,
): TemplatedAppLinkOpening {
    val intent = Intent(TemplatedAppProtocol.SERVICE_ACTION).setComponent(service)
    val broker = BrokerProtocol.find() ?: return openDirectTemplatedAppLink(intent, callbacks, events)
    val brokered = BrokeredTemplatedAppLink(broker, service, callbacks, events)
    return try {
        brokered.bind(intent)
        TemplatedAppLinkOpening.Opened(brokered)
    } catch (notGranted: SecurityException) {
        brokered.warn(
            "The templated app host broker does not let librehup bind $service, so librehup binds it",
            notGranted,
        )
        openDirectTemplatedAppLink(intent, callbacks, events)
    } catch (refused: Exception) {
        TemplatedAppLinkOpening.Refused(refused)
    }
}

private fun Context.openDirectTemplatedAppLink(
    intent: Intent,
    callbacks: Executor,
    events: TemplatedAppLinkEvents,
): TemplatedAppLinkOpening {
    val direct = DirectTemplatedAppLink(this, events)
    return try {
        val bound = bindService(intent, Context.BindServiceFlags.of(Context.BIND_AUTO_CREATE.toLong()), callbacks, direct)
        if (bound) {
            TemplatedAppLinkOpening.Opened(direct)
        } else {
            unbindService(direct)
            TemplatedAppLinkOpening.Refused(failure = null)
        }
    } catch (failure: SecurityException) {
        TemplatedAppLinkOpening.Refused(failure)
    }
}

private object BrokerProtocol {
    const val BROKER = "custom.car.projection.ICarAppHostBroker"
    const val CONNECTION = "custom.car.projection.ICarAppServiceConnection"
    const val BIND = IBinder.FIRST_CALL_TRANSACTION
    const val UNBIND = IBinder.FIRST_CALL_TRANSACTION + 1

    fun find(): IBinder? =
        try {
            Class.forName("android.os.ServiceManager")
                .getMethod("getService", String::class.java)
                .invoke(null, BROKER) as? IBinder
        } catch (absent: ReflectiveOperationException) {
            null.also { warn("The templated app host broker cannot be looked up", absent) }
        }
}

private enum class ConnectionCall(val code: Int) {
    Connected(IBinder.FIRST_CALL_TRANSACTION),
    Disconnected(IBinder.FIRST_CALL_TRANSACTION + 1),
    BindingDied(IBinder.FIRST_CALL_TRANSACTION + 2),
    NullBinding(IBinder.FIRST_CALL_TRANSACTION + 3),
    ;

    companion object {
        fun of(code: Int) = entries.firstOrNull { it.code == code }
    }
}

private class BrokeredTemplatedAppLink(
    private val broker: IBinder,
    private val service: ComponentName,
    private val callbacks: Executor,
    private val events: TemplatedAppLinkEvents,
) : Binder(), TemplatedAppLink {
    override val hostPackage = "android"
    private val ended = AtomicBoolean(false)

    override fun onTransact(code: Int, data: Parcel, reply: Parcel?, flags: Int): Boolean {
        val call = ConnectionCall.of(code) ?: return super.onTransact(code, data, reply, flags)
        if (Binder.getCallingUid() != Process.SYSTEM_UID) {
            throw SecurityException("Only the templated app host broker reports the templated app binding")
        }
        data.enforceInterface(BrokerProtocol.CONNECTION)
        require(data.readTypedObject(ComponentName.CREATOR) == service) {
            "The templated app host broker reported another service than $service"
        }
        val templatedApp = if (call == ConnectionCall.Connected) data.readStrongBinder() else null
        if (call == ConnectionCall.BindingDied || call == ConnectionCall.NullBinding) ended.set(true)
        callbacks.execute {
            when (call) {
                ConnectionCall.Connected -> templatedApp?.let(events::connected) ?: events.noBinder()
                ConnectionCall.Disconnected -> events.disconnected()
                ConnectionCall.BindingDied -> events.bindingDied()
                ConnectionCall.NullBinding -> events.noBinder()
            }
        }
        return true
    }

    fun bind(intent: Intent) = transact(BrokerProtocol.BIND) { writeTypedObject(intent, 0) }

    override fun close() {
        if (ended.compareAndSet(false, true)) transact(BrokerProtocol.UNBIND) { }
    }

    private fun transact(code: Int, write: Parcel.() -> Unit) {
        val data = Parcel.obtain()
        val reply = Parcel.obtain()
        try {
            data.writeInterfaceToken(BrokerProtocol.BROKER)
            data.write()
            data.writeStrongBinder(this)
            if (!broker.transact(code, data, reply, 0)) {
                throw UnsupportedOperationException("The templated app host broker does not know the call $code")
            }
            reply.readException()
        } finally {
            reply.recycle()
            data.recycle()
        }
    }
}

private class DirectTemplatedAppLink(private val context: Context, private val events: TemplatedAppLinkEvents) :
    ServiceConnection, TemplatedAppLink {
    override val hostPackage: String = context.packageName

    override fun close() = context.unbindService(this)

    override fun onServiceConnected(name: ComponentName, service: IBinder) = events.connected(service)

    override fun onServiceDisconnected(name: ComponentName) = events.disconnected()

    override fun onBindingDied(name: ComponentName) = events.bindingDied()

    override fun onNullBinding(name: ComponentName) = events.noBinder()
}
