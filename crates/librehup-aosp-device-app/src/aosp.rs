// SPDX-License-Identifier: GPL-3.0-only
#[cfg(target_os = "android")]
mod bluetooth;
#[cfg(target_os = "android")]
mod clock;
#[cfg(target_os = "android")]
mod constants;
#[cfg(target_os = "android")]
mod events;
#[cfg(target_os = "android")]
mod failures;
#[cfg(target_os = "android")]
mod host_activity;
#[cfg(target_os = "android")]
mod java;
#[cfg(target_os = "android")]
mod logs;
#[cfg(target_os = "android")]
mod render;
#[cfg(target_os = "android")]
mod settings;
#[cfg(target_os = "android")]
mod surface;
#[cfg(target_os = "android")]
mod surroundings;
#[cfg(target_os = "android")]
mod text_input;
mod thread_dump;
#[cfg(target_os = "android")]
mod worker;

#[cfg(target_os = "android")]
pub use worker::{
    DeviceWorkerError, InstallError, install, notifications_state,
    open_notification_access_settings, refresh_notification_settings, set_notification_settings,
};
