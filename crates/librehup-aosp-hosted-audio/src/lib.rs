// SPDX-License-Identifier: GPL-3.0-only
#![cfg_attr(not(target_os = "android"), forbid(unsafe_code))]

#[cfg(target_os = "android")]
mod aosp;

#[cfg(target_os = "android")]
pub use aosp::{
    AppAudioCall, AudioCallError, MappedRing, PlatformAudio, RingMapError, RingMemoryTooLarge,
    observe, ring_memory, system_page_size,
};
