// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
#![cfg_attr(not(target_os = "android"), forbid(unsafe_code))]

#[cfg(any(target_os = "android", test))]
mod aosp;

#[cfg(target_os = "android")]
pub use aosp::{
    DeviceWorkerError, InstallError, install, notifications_state,
    open_notification_access_settings, refresh_notification_settings, set_notification_settings,
};
