// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
#![cfg_attr(not(target_os = "android"), forbid(unsafe_code))]

#[cfg(target_os = "android")]
mod aosp;
mod change;
mod host;
mod platform;
#[cfg(any(target_os = "android", test))]
mod wire;
mod wire_error;

#[cfg(target_os = "android")]
pub use aosp::{
    HostedTemplatedAppChange, LatchedMaps, MapStreamError, MapSurfaceCause, MapSurfaceError,
    PlatformTemplatedApps, ShownMap, TemplatedAppEntryError, TemplatedAppMaps, TemplatedAppsError,
    TemplatedAppsGlue, TemplatedAppsHostId, TemplatedAppsLink, observe,
};
pub use change::{
    ListedTemplatedApp, SessionEnd, SessionToken, StartKind, StartRequestId, TemplatedAppChange,
};
pub use host::{HostNotice, PlatformCall, TemplatedAppHost, TemplatedAppHostError};
pub use platform::{StartAnswer, TemplatedAppPlatform};
pub use wire_error::WireError;
