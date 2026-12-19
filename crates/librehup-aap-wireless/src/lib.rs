// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

mod bluetooth;
mod registration;
mod wifi_projection;

pub use bluetooth::{BluetoothCommand, BluetoothEvent, BluetoothService};
pub use registration::WirelessRegistration;
pub use wifi_projection::{
    AccessPoint, AccessPointType, Password, SecurityMode, WifiProjectionCommand,
    WifiProjectionEvent, WifiProjectionService,
};
