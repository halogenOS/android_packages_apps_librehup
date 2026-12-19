// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

#[cfg(target_os = "android")]
mod aosp;
#[cfg(any(target_os = "android", all(test, target_os = "linux")))]
mod fence_waiter;
mod hosted;

#[cfg(target_os = "android")]
pub use aosp::{
    LatchedWindows, WindowStreamCause, WindowStreamError, WindowStreams, WindowSurfaceError,
};
#[cfg(target_os = "android")]
pub use fence_waiter::FenceWaiterError;
pub use hosted::{HostedWindowContent, HostedWindowContents, ShownWindows};
