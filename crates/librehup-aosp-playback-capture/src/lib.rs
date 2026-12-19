// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
#![cfg_attr(not(target_os = "android"), forbid(unsafe_code))]

#[cfg(target_os = "android")]
mod aosp;
mod flow;
mod format;
mod media_volume;
#[cfg(test)]
mod tests;

#[cfg(target_os = "android")]
pub use aosp::{
    AudioFormat, AudioRecord, CaptureEnd, CaptureError, CaptureRecord, CaptureStartError,
    ConsentError, ConsentScreen, EndedCapture, JavaGuard, OfferError, OutputFormatCodes,
    OutputFormatRefusal, PlaybackCapture, ProjectionAnswer, ProjectionConsent, ReadSize,
    ReadStartError, RecordReading, ScreenHandle, UnclaimedAnswer, VolumeError, observe_consent,
    other_apps_usages, post_offer, remove_offer, restore_media_volume,
};
pub use flow::{
    AnsweredScreen, AskId, AudioPath, CaptureAction, CaptureFlow, ConsentAnswer, ConsentFollowUp,
    ConsentRefusal, DirectOutputsApi, OpenedScreen,
};
pub use format::capture_format;
pub use media_volume::{MediaVolume, MediaVolumeStore, SavedVolume};
