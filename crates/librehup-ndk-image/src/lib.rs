// SPDX-License-Identifier: GPL-3.0-only
#![cfg_attr(not(target_os = "android"), forbid(unsafe_code))]

#[cfg(target_os = "android")]
mod aosp;
#[cfg(any(target_os = "android", test))]
mod ladder;
#[cfg(any(target_os = "android", test))]
mod square;

#[cfg(target_os = "android")]
pub use aosp::{
    DecoderStatus, EncodedPicture, ImageError, LARGEST_PICTURE_SIDE, encode_square_png,
    read_picture,
};
