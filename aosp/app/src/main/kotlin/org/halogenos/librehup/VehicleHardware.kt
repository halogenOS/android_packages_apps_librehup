// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.location.Location
import android.os.Parcel
import android.os.SystemClock

private enum class HardwareCall(override val id: Int) : TemplatedAppMethod {
    Get(1),
    Subscribe(2),
    Unsubscribe(3),
}

private enum class HardwareResultMethod(override val id: Int) : TemplatedAppMethod {
    Result(1),
}

internal enum class VehicleReading(val resultType: Int, val takesUpdateRate: Boolean) {
    Speed(5, takesUpdateRate = false),
    EnergyLevel(4, takesUpdateRate = false),
    Location(23, takesUpdateRate = true),
    ;

    fun accepts(parameters: BundledValue?) = takesUpdateRate || parameters == null

    companion object {
        fun of(resultType: Int) = entries.firstOrNull { it.resultType == resultType }
    }
}

private enum class VehicleValueStatus(val code: Int) {
    Unknown(0),
    Success(1),
    Unavailable(3),
}

private const val ALL_ROWS = 0
private const val ALL_COLUMNS = 16

private val wholeVehicle
    get() =
        encodedObject("androidx.car.app.hardware.common.CarZone") {
            field("mRow", encodedInt(ALL_ROWS))
            field("mColumn", encodedInt(ALL_COLUMNS))
        }

private fun encodedVehicleValue(value: EncodedBundle?, atMillis: Long, status: VehicleValueStatus) =
    encodedObject("androidx.car.app.hardware.common.CarValue") {
        field("mValue", value)
        field("mTimestampMillis", encodedLong(atMillis))
        field("mStatus", encodedInt(status.code))
        field("mCarZones", encodedList(listOf(wholeVehicle)))
    }

private val unknownVehicleValue get() = encodedVehicleValue(value = null, atMillis = 0, status = VehicleValueStatus.Unknown)

private class Measured<T : Any>(val value: T?, val atMillis: Long) {
    fun encoded(encode: (T) -> EncodedBundle) =
        encodedVehicleValue(
            value = value?.let(encode),
            atMillis = atMillis,
            status = if (value == null) VehicleValueStatus.Unavailable else VehicleValueStatus.Success,
        )
}

internal class HardwareResultReceiver(
    val session: SessionToken,
    val resultType: Int,
    val reading: VehicleReading?,
    val result: TemplatedAppRemote,
    val done: TemplatedAppReply,
)

internal class VehicleHardware {
    private var speed = Measured<Float>(null, SystemClock.elapsedRealtime())
    private var fuel = Measured<Float>(null, SystemClock.elapsedRealtime())
    private var location = Measured<Location>(null, SystemClock.elapsedRealtime())
    private val subscriptions = mutableListOf<HardwareResultReceiver>()

    fun setSpeed(metersPerSecond: Double?) {
        speed = Measured(metersPerSecond?.toFloat(), SystemClock.elapsedRealtime())
        publish(VehicleReading.Speed)
    }

    fun setFuel(percent: Double?) {
        fuel = Measured(percent?.toFloat(), SystemClock.elapsedRealtime())
        publish(VehicleReading.EnergyLevel)
    }

    fun setLocation(latitude: Double, longitude: Double, accuracyMeters: Double?) {
        val now = SystemClock.elapsedRealtime()
        val fix = Location("vehicle").apply {
            this.latitude = latitude
            this.longitude = longitude
            accuracyMeters?.let { accuracy = it.toFloat() }
            elapsedRealtimeNanos = SystemClock.elapsedRealtimeNanos()
            time = System.currentTimeMillis()
        }
        location = Measured(fix, now)
        publish(VehicleReading.Location)
    }

    fun dropLocation() {
        location = Measured(null, SystemClock.elapsedRealtime())
        publish(VehicleReading.Location)
    }

    fun answer(receiver: HardwareResultReceiver, ongoing: Boolean) {
        if (ongoing && receiver.reading != null) {
            unsubscribe(receiver.session, receiver.resultType)
            subscriptions += receiver
        }
        send(receiver)
    }

    fun unsubscribe(session: SessionToken, resultType: Int) {
        subscriptions.removeAll { it.session == session && it.resultType == resultType }
    }

    fun forget(session: SessionToken) {
        subscriptions.removeAll { it.session == session }
    }

    private fun publish(reading: VehicleReading) =
        subscriptions.filter { it.reading == reading }.forEach(::send)

    private fun encoded(reading: VehicleReading): EncodedBundle =
        when (reading) {
            VehicleReading.Speed -> encodedObject("androidx.car.app.hardware.info.Speed") {
                field("mRawSpeedMetersPerSecond", speed.encoded(::encodedFloat))
                field("mDisplaySpeedMetersPerSecond", speed.encoded(::encodedFloat))
                field("mSpeedDisplayUnit", unknownVehicleValue)
            }
            VehicleReading.EnergyLevel -> encodedObject("androidx.car.app.hardware.info.EnergyLevel") {
                field("mBatteryPercent", unknownVehicleValue)
                field("mFuelPercent", fuel.encoded(::encodedFloat))
                field("mEnergyIsLow", unknownVehicleValue)
                field("mRangeRemainingMeters", unknownVehicleValue)
                field("mDistanceDisplayUnit", unknownVehicleValue)
                field("mFuelVolumeDisplayUnit", unknownVehicleValue)
            }
            VehicleReading.Location -> encodedObject("androidx.car.app.hardware.info.CarHardwareLocation") {
                field("mLocation", location.encoded(::encodedParcelable))
            }
        }

    private fun send(receiver: HardwareResultReceiver) =
        receiver.session.reporting {
            val reading = receiver.reading
            receiver.result.call(HardwareResultMethod.Result) {
                writeInt(receiver.resultType)
                writeFlag(reading != null)
                writeBundled(reading?.let(::encoded))
                writeReply(receiver.done)
            }
        }
}

internal class VehicleHardwareHost(
    private val calls: TemplatedAppCalls,
    private val hardware: VehicleHardware,
) : TemplatedAppHostStub(TemplatedAppInterface.CarHardwareHost, calls.caller::check) {
    private val done = calls.replied("a vehicle hardware result")

    override fun serve(code: Int, data: Parcel): HostAnswer? {
        val call = methodOf<HardwareCall>(code) ?: return null
        val resultType = data.readInt()
        if (call == HardwareCall.Unsubscribe) {
            calls.post { hardware.unsubscribe(calls.token, resultType) }
        } else {
            val parameters = data.readBundled(WirePath.of("the vehicle hardware parameters"))
            val result = requireNotNull(data.readStrongBinder()) {
                "The templated app asked for vehicle hardware without a result"
            }
            val receiver = HardwareResultReceiver(
                session = calls.token,
                resultType = resultType,
                reading = VehicleReading.of(resultType)?.takeIf { it.accepts(parameters) },
                result = TemplatedAppRemote(result, TemplatedAppInterface.CarHardwareResult),
                done = done,
            )
            calls.post { hardware.answer(receiver, ongoing = call == HardwareCall.Subscribe) }
        }
        return HostAnswer.Done
    }
}
