// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_wireless_transport::BluetoothAddress;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum VehicleSignal {
    LinkUp(BluetoothAddress),
    LinkDown(BluetoothAddress),
    LinkEncrypted(BluetoothAddress),
    AudioProfile {
        vehicle: BluetoothAddress,
        profile: AudioProfile,
        state: ProfileState,
    },
    AudioProfilePresent {
        vehicle: BluetoothAddress,
        profile: AudioProfile,
    },
    BondsChanged,
    BluetoothOn,
    BluetoothOff,
    WifiOn,
    WifiOff,
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum AudioProfile {
    HandsFree,
    Media,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProfileState {
    Disconnected,
    Connecting,
    Connected,
    Disconnecting,
}

impl ProfileState {
    #[must_use]
    pub const fn is_changing(self) -> bool {
        match self {
            Self::Connecting | Self::Disconnecting => true,
            Self::Disconnected | Self::Connected => false,
        }
    }
}
