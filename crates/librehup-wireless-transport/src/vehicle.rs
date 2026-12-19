// SPDX-License-Identifier: GPL-3.0-only
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum WirelessStage {
    Bluetooth,
    WifiDetails,
    VehicleWifiStart,
    WifiJoin,
    Projection,
}

impl WirelessStage {
    pub const ALL: [Self; 5] = [
        Self::Bluetooth,
        Self::WifiDetails,
        Self::VehicleWifiStart,
        Self::WifiJoin,
        Self::Projection,
    ];

    #[must_use]
    pub const fn step(self) -> u8 {
        match self {
            Self::Bluetooth => 1,
            Self::WifiDetails => 2,
            Self::VehicleWifiStart => 3,
            Self::WifiJoin => 4,
            Self::Projection => 5,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FailureReason {
    BluetoothOff,
    BluetoothUnavailable,
    PermissionMissing,
    WifiNotJoined,
    VehicleWifiNotStarted,
    VehicleWifiDisabled,
    ProjectionAlreadyStarted,
    SetupUnsupported,
    ConnectionFailed,
    VpnCoversVehicle,
    VpnRequired,
    VehicleNotPaired,
    CheckDevice,
}

impl FailureReason {
    #[must_use]
    pub const fn needs_person(self) -> bool {
        match self {
            Self::SetupUnsupported
            | Self::VpnCoversVehicle
            | Self::VpnRequired
            | Self::VehicleNotPaired
            | Self::CheckDevice => true,
            Self::BluetoothOff
            | Self::BluetoothUnavailable
            | Self::PermissionMissing
            | Self::WifiNotJoined
            | Self::VehicleWifiNotStarted
            | Self::VehicleWifiDisabled
            | Self::ProjectionAlreadyStarted
            | Self::ConnectionFailed => false,
        }
    }
}
