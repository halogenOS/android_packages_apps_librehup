// SPDX-License-Identifier: GPL-3.0-only
#[cfg(target_os = "android")]
mod aosp;

#[cfg(target_os = "android")]
pub use aosp::{
    AccessNotice, ConnectionNotice, ForegroundError, ForegroundStart, MediaProjectionType,
    NoticeError, ServiceTypeError, add_media_projection, post_access_notice, start, stop,
};
