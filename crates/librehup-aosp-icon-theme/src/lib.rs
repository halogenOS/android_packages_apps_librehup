// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

#[cfg(target_os = "android")]
mod aosp;

#[cfg(target_os = "android")]
pub use aosp::{ThemedIconsError, read_launcher_themed_icons};
