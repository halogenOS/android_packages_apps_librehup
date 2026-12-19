// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
#![cfg_attr(not(target_os = "android"), forbid(unsafe_code))]

#[cfg(target_os = "android")]
mod aosp;
#[cfg(any(target_os = "android", test))]
mod device_name;
#[cfg(any(target_os = "android", test))]
mod event;
#[cfg(any(target_os = "android", test))]
mod format;
#[cfg(any(target_os = "android", test))]
mod header;
#[cfg(any(target_os = "android", test))]
mod memory;
#[cfg(any(target_os = "android", test))]
mod outputs;
#[cfg(any(target_os = "android", test))]
mod registrations;
#[cfg(any(target_os = "android", test))]
mod ring;
#[cfg(test)]
mod test_memory;

#[cfg(target_os = "android")]
pub use aosp::{
    DirectOutputs, MappedOutputEvent, OpenError, RegisterError, direct_outputs_api, observe,
};
#[cfg(target_os = "android")]
pub use device_name::{BlankDeviceName, OutputDeviceName};
#[cfg(target_os = "android")]
pub use event::PlayError;
#[cfg(target_os = "android")]
pub use format::RingFormatRefusal;
#[cfg(target_os = "android")]
pub use header::LayoutRefusal;
#[cfg(target_os = "android")]
pub use outputs::{DeviceOutputs, PlayRefusal, StreamId};
