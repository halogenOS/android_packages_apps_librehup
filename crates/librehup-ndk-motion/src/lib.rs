// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
#![cfg_attr(not(target_os = "android"), forbid(unsafe_code))]

#[cfg(target_os = "android")]
mod aosp;
#[cfg(any(target_os = "android", test))]
mod clock;

#[cfg(target_os = "android")]
pub use aosp::{MotionError, MotionSensing, MotionSensor};
