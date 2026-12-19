// SPDX-License-Identifier: GPL-3.0-only
#[cfg(target_os = "android")]
mod aosp;
mod cable;
#[cfg(target_os = "android")]
mod cable_report;
#[cfg(target_os = "android")]
mod split;
#[cfg(target_os = "android")]
mod store;
mod stream;

#[cfg(target_os = "android")]
pub use aosp::{AccessoryOutcome, OpenError, subscribe_accessories, take_accessory};
pub use cable::{UsbCable, UsbVehicleAttach, UsbVehicleIdentity, VehicleApproval};
#[cfg(target_os = "android")]
pub use cable_report::{
    observe_cable, observe_usb_approved_by_user, observe_usb_attach, observe_usb_present,
    open_attached, request_approval,
};
#[cfg(target_os = "android")]
pub use split::{AccessoryParts, AccessoryReadCancellation, AccessoryReader, AccessorySplitError};
pub use stream::AccessoryStream;
