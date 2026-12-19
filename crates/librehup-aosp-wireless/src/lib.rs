// SPDX-License-Identifier: GPL-3.0-only
#![cfg_attr(not(target_os = "android"), forbid(unsafe_code))]

#[cfg(any(target_os = "android", test))]
mod cancellation;
#[cfg(any(target_os = "android", test))]
mod connect_abort;
mod signal;
mod wifi_handover;

pub use signal::{AudioProfile, ProfileState, VehicleSignal};
pub use wifi_handover::{PathKind, StopMode, WifiHandover, WifiLeaseHandle};

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct PathRun(u64);

impl PathRun {
    #[must_use]
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    #[must_use]
    pub const fn as_u64(self) -> u64 {
        self.0
    }
}

#[cfg(target_os = "android")]
mod aosp;

#[cfg(target_os = "android")]
pub use aosp::{
    AospError, AospPlatform, JavaOperation, PathOutcome, PathReport, PathStart, ProjectionError,
    SignalError, WirelessError, clear_wifi_handover, close_listen_servers, finish_path,
    observe_vehicle_signals, start_path, stop_path,
};
