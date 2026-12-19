// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.content.Intent
import android.os.Parcel
import android.text.TextUtils

internal interface TemplatedAppHostCalls {
    fun startCarApp(intent: Intent)

    fun finish()

    fun invalidate()

    fun showToast(text: String, long: Boolean)

    fun setSurfaceCallback(callback: SurfaceCallbackProxy?)

    fun showAlert(alert: Alert)

    fun dismissAlert(id: Int)

    fun startNavigation()

    fun endNavigation()

    fun updateTrip(trip: Trip)

    fun updateSuggestions(suggestions: List<Suggestion>)
}

private enum class ContentLimitType(val code: Int) {
    List(0),
    Grid(1),
    PlaceList(2),
    RouteList(3),
    Pane(4),
    ;

    companion object {
        fun of(code: Int) = entries.firstOrNull { it.code == code }
    }
}

private enum class StartTemplatedAppMethod(override val id: Int) : TemplatedAppMethod { StartCarApp(1) }

private enum class AppHostMethod(override val id: Int) : TemplatedAppMethod {
    Invalidate(1),
    ShowToast(2),
    SetSurfaceCallback(3),
    SendLocation(4),
    ShowAlert(5),
    DismissAlert(6),
    OpenMicrophone(7),
}

private enum class NavigationHostMethod(override val id: Int) : TemplatedAppMethod {
    NavigationStarted(1),
    NavigationEnded(2),
    UpdateTrip(3),
}

private enum class ConstraintHostMethod(override val id: Int) : TemplatedAppMethod {
    GetContentLimit(1),
    IsAppDrivenRefreshEnabled(2),
}

private enum class SuggestionHostMethod(override val id: Int) : TemplatedAppMethod { UpdateSuggestions(1) }

private enum class TemplatedHostMethod(override val id: Int) : TemplatedAppMethod {
    StartCarApp(1),
    GetHost(2),
    Finish(3),
}

private const val LONG_TOAST = 1

private fun Parcel.readIntent(): Intent =
    requireNotNull(readTypedObject(Intent.CREATOR)) { "The templated app asked to start no intent" }

internal class TemplatedAppHostBinders(
    private val calls: TemplatedAppCalls,
    private val host: TemplatedAppHostCalls,
    hardware: VehicleHardware,
) {
    private val checkCaller = calls.caller::check
    private val vehicleHardware = VehicleHardwareHost(calls, hardware)

    val startCarApp = object : TemplatedAppHostStub(TemplatedAppInterface.StartCarApp, checkCaller) {
        override fun serve(code: Int, data: Parcel): HostAnswer? =
            when (methodOf<StartTemplatedAppMethod>(code)) {
                StartTemplatedAppMethod.StartCarApp -> doneAfter { host.startCarApp(data.readIntent()) }
                null -> null
            }
    }

    private val app = object : TemplatedAppHostStub(TemplatedAppInterface.AppHost, checkCaller) {
        override fun serve(code: Int, data: Parcel): HostAnswer? =
            when (methodOf<AppHostMethod>(code)) {
                AppHostMethod.Invalidate -> doneAfter { calls.post(host::invalidate) }
                AppHostMethod.ShowToast -> doneAfter {
                    val shown = requireNotNull(data.readTypedObject(TextUtils.CHAR_SEQUENCE_CREATOR)) {
                        "The templated app showed a toast without its text"
                    }.toString()
                    val long = data.readInt() == LONG_TOAST
                    calls.post { host.showToast(shown, long) }
                }
                AppHostMethod.SetSurfaceCallback -> doneAfter {
                    val callback = data.readStrongBinder()?.let(::SurfaceCallbackProxy)
                    calls.post { host.setSurfaceCallback(callback) }
                }
                AppHostMethod.SendLocation -> HostAnswer.Done
                AppHostMethod.ShowAlert -> doneAfter {
                    val alert = data.readBundled(WirePath.of("showAlert"))
                    calls.post { host.showAlert(Alert.decode(alert, "showAlert")) }
                }
                AppHostMethod.DismissAlert -> doneAfter {
                    val alertId = data.readInt()
                    calls.post { host.dismissAlert(alertId) }
                }
                AppHostMethod.OpenMicrophone ->
                    throw UnsupportedOperationException(
                        "The host does not record the microphone of the vehicle for templated apps",
                    )
                null -> null
            }
    }

    private val navigation = object : TemplatedAppHostStub(TemplatedAppInterface.NavigationHost, checkCaller) {
        override fun serve(code: Int, data: Parcel): HostAnswer? =
            when (methodOf<NavigationHostMethod>(code)) {
                NavigationHostMethod.NavigationStarted -> doneAfter { calls.post(host::startNavigation) }
                NavigationHostMethod.NavigationEnded -> doneAfter { calls.post(host::endNavigation) }
                NavigationHostMethod.UpdateTrip -> doneAfter {
                    val trip = data.readBundled(WirePath.of("updateTrip"))
                    calls.post { host.updateTrip(Trip.decode(trip, "updateTrip")) }
                }
                null -> null
            }
    }

    private val constraints = object : TemplatedAppHostStub(TemplatedAppInterface.ConstraintHost, checkCaller) {
        override fun serve(code: Int, data: Parcel): HostAnswer? =
            when (methodOf<ConstraintHostMethod>(code)) {
                ConstraintHostMethod.GetContentLimit -> {
                    val type = data.readInt()
                    requireNotNull(ContentLimitType.of(type)) {
                        "The templated app asked for the limit of the unknown content $type"
                    }
                    HostAnswer.Number(Int.MAX_VALUE)
                }
                ConstraintHostMethod.IsAppDrivenRefreshEnabled -> HostAnswer.Flag(false)
                null -> null
            }
    }

    private val suggestions = object : TemplatedAppHostStub(TemplatedAppInterface.SuggestionHost, checkCaller) {
        override fun serve(code: Int, data: Parcel): HostAnswer? =
            when (methodOf<SuggestionHostMethod>(code)) {
                SuggestionHostMethod.UpdateSuggestions -> doneAfter {
                    val list = data.readBundled(WirePath.of("updateSuggestions"))
                    calls.post { host.updateSuggestions(Suggestion.listed().decode(list, "updateSuggestions")) }
                }
                null -> null
            }
    }

    val root = object : TemplatedAppHostStub(TemplatedAppInterface.CarHost, checkCaller) {
        override fun serve(code: Int, data: Parcel): HostAnswer? =
            when (methodOf<TemplatedHostMethod>(code)) {
                TemplatedHostMethod.StartCarApp -> doneAfter { host.startCarApp(data.readIntent()) }
                TemplatedHostMethod.GetHost -> HostAnswer.Remote(
                    when (data.readString()?.let(TemplatedHostService::of)) {
                        TemplatedHostService.App -> app
                        TemplatedHostService.Navigation -> navigation
                        TemplatedHostService.Constraints -> constraints
                        TemplatedHostService.Suggestion -> suggestions
                        TemplatedHostService.Hardware -> vehicleHardware
                        null -> null
                    },
                )
                TemplatedHostMethod.Finish -> doneAfter { calls.post(host::finish) }
                null -> null
            }
    }
}
