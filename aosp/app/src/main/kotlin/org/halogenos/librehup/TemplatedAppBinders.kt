// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.os.Binder
import android.os.IBinder
import android.os.Parcel

internal enum class TemplatedAppInterface(val descriptor: String, val version: Int?) {
    CarApp("androidx.car.app.ICarApp", 1),
    CarHost("androidx.car.app.ICarHost", 1),
    AppHost("androidx.car.app.IAppHost", 1),
    AppManager("androidx.car.app.IAppManager", 1),
    OnDoneCallback("androidx.car.app.IOnDoneCallback", 1),
    StartCarApp("androidx.car.app.IStartCarApp", 1),
    SurfaceCallback("androidx.car.app.ISurfaceCallback", 1),
    ConstraintHost("androidx.car.app.constraints.IConstraintHost", 1),
    NavigationHost("androidx.car.app.navigation.INavigationHost", 1),
    NavigationManager("androidx.car.app.navigation.INavigationManager", 1),
    SuggestionHost("androidx.car.app.suggestion.ISuggestionHost", 1),
    CarHardwareHost("androidx.car.app.hardware.ICarHardwareHost", null),
    CarHardwareResult("androidx.car.app.hardware.ICarHardwareResult", null),
    RemoteList("androidx.car.app.serialization.IRemoteList", 1),
    OnClickListener("androidx.car.app.model.IOnClickListener", 1),
    OnCheckedChangeListener("androidx.car.app.model.IOnCheckedChangeListener", 1),
    OnSelectedListener("androidx.car.app.model.IOnSelectedListener", 1),
    OnContentRefreshListener("androidx.car.app.model.IOnContentRefreshListener", 1),
    SearchCallback("androidx.car.app.model.ISearchCallback", 1),
    InputCallback("androidx.car.app.model.IInputCallback", 1),
    TabCallback("androidx.car.app.model.ITabCallback", 1),
    AlertCallback("androidx.car.app.model.IAlertCallback", 1),
    TelephoneKeypadCallback("androidx.car.app.model.ITelephoneKeypadCallback", 1),
    PanModeListener("androidx.car.app.navigation.model.IPanModeListener", 1),
}

internal interface TemplatedAppMethod {
    val id: Int

    val code: Int get() = IBinder.FIRST_CALL_TRANSACTION + id
}

internal inline fun <reified M> methodOf(code: Int): M? where M : Enum<M>, M : TemplatedAppMethod =
    enumValues<M>().firstOrNull { it.code == code }

internal class TemplatedAppRemote(val binder: IBinder, private val face: TemplatedAppInterface) {
    fun call(method: TemplatedAppMethod, write: Parcel.() -> Unit) {
        val data = Parcel.obtain()
        try {
            data.writeInterfaceToken(face.descriptor)
            data.write()
            if (!binder.transact(method.code, data, null, IBinder.FLAG_ONEWAY)) {
                throw UnsupportedOperationException("The templated app does not take the call ${method.code} of $face")
            }
        } finally {
            data.recycle()
        }
    }
}

internal fun Parcel.writeReply(reply: TemplatedAppReply) = writeStrongBinder(reply)

internal fun Parcel.writeFlag(flag: Boolean) = writeInt(if (flag) 1 else 0)

internal sealed interface HostAnswer {
    fun writeTo(reply: Parcel)

    data object Done : HostAnswer {
        override fun writeTo(reply: Parcel) = Unit
    }

    data class Number(val value: Int) : HostAnswer {
        override fun writeTo(reply: Parcel) = reply.writeInt(value)
    }

    data class Flag(val value: Boolean) : HostAnswer {
        override fun writeTo(reply: Parcel) = reply.writeFlag(value)
    }

    data class Remote(val binder: IBinder?) : HostAnswer {
        override fun writeTo(reply: Parcel) = reply.writeStrongBinder(binder)
    }
}

internal inline fun doneAfter(work: () -> Unit): HostAnswer {
    work()
    return HostAnswer.Done
}

internal abstract class TemplatedAppHostStub(
    private val face: TemplatedAppInterface,
    private val checkCaller: () -> Unit,
) : Binder() {
    init {
        attachInterface(null, face.descriptor)
    }

    protected abstract fun serve(code: Int, data: Parcel): HostAnswer?

    final override fun onTransact(code: Int, data: Parcel, reply: Parcel?, flags: Int): Boolean {
        if (code !in IBinder.FIRST_CALL_TRANSACTION..IBinder.LAST_CALL_TRANSACTION) {
            return super.onTransact(code, data, reply, flags)
        }
        val version = face.version
        if (code == IBinder.LAST_CALL_TRANSACTION && version != null) {
            data.enforceInterface(face.descriptor)
            reply?.writeNoException()
            reply?.writeInt(version)
            return true
        }
        checkCaller()
        data.enforceInterface(face.descriptor)
        val answer = serve(code, data) ?: return super.onTransact(code, data, reply, flags)
        reply?.let {
            it.writeNoException()
            answer.writeTo(it)
        }
        return true
    }
}

private enum class DoneMethod(override val id: Int) : TemplatedAppMethod {
    Success(1),
    Failure(2),
}

internal class TemplatedAppReply(
    checkCaller: () -> Unit,
    private val onSuccess: (BundledValue?) -> Unit,
    private val onFailure: (BundledValue?) -> Unit,
) : TemplatedAppHostStub(TemplatedAppInterface.OnDoneCallback, checkCaller) {
    override fun serve(code: Int, data: Parcel): HostAnswer? {
        val method = methodOf<DoneMethod>(code) ?: return null
        val response = data.readBundled(WirePath.of("the answer of the templated app"))
        when (method) {
            DoneMethod.Success -> onSuccess(response)
            DoneMethod.Failure -> onFailure(response)
        }
        return HostAnswer.Done
    }
}
