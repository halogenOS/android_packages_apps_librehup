// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.bluetooth.BluetoothA2dp
import android.bluetooth.BluetoothAdapter
import android.bluetooth.BluetoothDevice
import android.bluetooth.BluetoothHeadset
import android.bluetooth.BluetoothManager
import android.bluetooth.BluetoothProfile
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.net.wifi.WifiManager

private typealias Sighting = (Context, Intent) -> Unit

private val Intent.vehicle: String?
    get() = getParcelableExtra(BluetoothDevice.EXTRA_DEVICE, BluetoothDevice::class.java)?.address

private val Intent.classicVehicle: String?
    get() = vehicle.takeIf {
        getIntExtra(BluetoothDevice.EXTRA_TRANSPORT, BluetoothDevice.TRANSPORT_AUTO) != BluetoothDevice.TRANSPORT_LE
    }

private fun audioProfile(profile: Int): Sighting = { _, intent ->
    val vehicle = intent.vehicle
    if (vehicle != null && intent.hasExtra(BluetoothProfile.EXTRA_STATE)) {
        val state = intent.getIntExtra(BluetoothProfile.EXTRA_STATE, BluetoothProfile.STATE_DISCONNECTED)
        NativeEntry.vehicleAudioProfileChanged(vehicle, profile, state)
    }
}

class VehicleSightings : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (isInitialStickyBroadcast) return
        val sighting = SIGHTINGS[intent.action] ?: return
        try {
            sighting(context, intent)
        } catch (failure: IllegalStateException) {
            warn("the native side did not take a vehicle sighting", failure)
        }
    }

    companion object {
        private val SIGHTINGS: Map<String, Sighting> = mapOf(
            BluetoothDevice.ACTION_ACL_CONNECTED to { context, intent ->
                intent.classicVehicle?.let { vehicle ->
                    NativeEntry.vehicleLinkUp(vehicle)
                    ConnectedAudioProfiles.reportConnected(context, vehicle)
                }
            },
            BluetoothDevice.ACTION_ACL_DISCONNECTED to { _, intent ->
                intent.classicVehicle?.let(NativeEntry::vehicleLinkDown)
            },
            BluetoothDevice.ACTION_ENCRYPTION_CHANGE to { _, intent ->
                if (intent.getBooleanExtra(BluetoothDevice.EXTRA_ENCRYPTION_ENABLED, false)) {
                    intent.classicVehicle?.let(NativeEntry::vehicleLinkEncrypted)
                }
            },
            BluetoothHeadset.ACTION_CONNECTION_STATE_CHANGED to audioProfile(BluetoothProfile.HEADSET),
            BluetoothA2dp.ACTION_CONNECTION_STATE_CHANGED to audioProfile(BluetoothProfile.A2DP),
            BluetoothDevice.ACTION_BOND_STATE_CHANGED to { _, _ -> NativeEntry.bondsChanged() },
            BluetoothAdapter.ACTION_STATE_CHANGED to { _, intent ->
                when (intent.getIntExtra(BluetoothAdapter.EXTRA_STATE, BluetoothAdapter.ERROR)) {
                    BluetoothAdapter.STATE_TURNING_OFF, BluetoothAdapter.STATE_OFF -> {
                        WirelessGlue.closeListenServers()
                        NativeEntry.bluetoothTurnedOff()
                    }
                    BluetoothAdapter.STATE_ON -> NativeEntry.bluetoothTurnedOn()
                }
            },
            WifiManager.WIFI_STATE_CHANGED_ACTION to { _, intent ->
                when (intent.getIntExtra(WifiManager.EXTRA_WIFI_STATE, WifiManager.WIFI_STATE_UNKNOWN)) {
                    WifiManager.WIFI_STATE_ENABLED -> NativeEntry.wifiTurnedOn()
                    WifiManager.WIFI_STATE_DISABLING, WifiManager.WIFI_STATE_DISABLED -> {
                        NativeEntry.wifiTurnedOff()
                    }
                }
            },
        )

        private val WHILE_RUNNING = listOf(
            BluetoothDevice.ACTION_ENCRYPTION_CHANGE,
            BluetoothDevice.ACTION_BOND_STATE_CHANGED,
            BluetoothAdapter.ACTION_STATE_CHANGED,
            WifiManager.WIFI_STATE_CHANGED_ACTION,
        )

        fun followWhileRunning(context: Context) {
            val filter = IntentFilter().apply { WHILE_RUNNING.forEach(::addAction) }
            context.registerReceiver(VehicleSightings(), filter, Context.RECEIVER_EXPORTED)
            reportInitialRadios(context)
            ConnectedAudioProfiles.reportExisting(context)
        }

        private fun reportInitialRadios(context: Context) {
            try {
                val adapter = context.getSystemService(BluetoothManager::class.java)?.adapter
                if (adapter != null) {
                    if (adapter.isEnabled) {
                        NativeEntry.bluetoothTurnedOn()
                    } else {
                        NativeEntry.bluetoothTurnedOff()
                    }
                }
                val wifi = context.getSystemService(WifiManager::class.java)
                if (wifi != null) {
                    if (wifi.isWifiEnabled) {
                        NativeEntry.wifiTurnedOn()
                    } else {
                        NativeEntry.wifiTurnedOff()
                    }
                }
            } catch (failure: IllegalStateException) {
                warn("the native side did not take the initial radio states", failure)
            }
        }
    }
}

private object ConnectedAudioProfiles {
    private val PROFILES = listOf(BluetoothProfile.HEADSET, BluetoothProfile.A2DP)
    private val ACTIVE_STATES = intArrayOf(
        BluetoothProfile.STATE_CONNECTING,
        BluetoothProfile.STATE_CONNECTED,
    )

    fun reportExisting(context: Context) {
        queryActive(
            context,
            matches = { _ -> true },
            deliver = { address, profile, state ->
                if (state == BluetoothProfile.STATE_CONNECTED) {
                    NativeEntry.vehicleAudioProfilePresent(address, profile)
                } else {
                    NativeEntry.vehicleAudioProfileChanged(address, profile, state)
                }
            },
        )
    }

    fun reportConnected(context: Context, vehicle: String) {
        queryActive(
            context,
            matches = { it.equals(vehicle, ignoreCase = true) },
            deliver = NativeEntry::vehicleAudioProfileChanged,
        )
    }

    private fun queryActive(
        context: Context,
        matches: (String) -> Boolean,
        deliver: (String, Int, Int) -> Unit,
    ) {
        val adapter = context.getSystemService(BluetoothManager::class.java)?.adapter ?: return
        PROFILES.forEach { profile ->
            val listener = object : BluetoothProfile.ServiceListener {
                override fun onServiceConnected(profile: Int, proxy: BluetoothProfile) {
                    try {
                        proxy.getDevicesMatchingConnectionStates(ACTIVE_STATES)
                            .filter { matches(it.address) }
                            .forEach { deliver(it.address, profile, proxy.getConnectionState(it)) }
                    } catch (failure: SecurityException) {
                        ConnectedAudioProfiles.warn("the connected audio devices cannot be read", failure)
                    } catch (failure: IllegalStateException) {
                        ConnectedAudioProfiles.warn("the native side did not take a connected audio profile", failure)
                    } finally {
                        adapter.closeProfileProxy(profile, proxy)
                    }
                }

                override fun onServiceDisconnected(profile: Int) {}
            }
            if (!adapter.getProfileProxy(context, listener, profile)) {
                warn("the audio profile $profile cannot be read")
            }
        }
    }
}
