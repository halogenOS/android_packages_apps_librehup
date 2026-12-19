// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
mod audio_format;
mod capture;
mod consent;
mod constants;
mod java;
mod media_volume;
mod offer;
mod other_apps;
mod record_reading;

pub use capture::{CaptureError, CaptureRecord, CaptureStartError, PlaybackCapture};
pub use consent::{
    ConsentError, ConsentScreen, ProjectionAnswer, ProjectionConsent, ScreenHandle,
    UnclaimedAnswer, observe_consent,
};
pub use java::{AudioFormat, AudioRecord, JavaGuard};
pub use media_volume::{VolumeError, restore_media_volume};
pub use offer::{OfferError, post_offer, remove_offer};
pub use other_apps::{OutputFormatCodes, OutputFormatRefusal, other_apps_usages};
pub use record_reading::{CaptureEnd, EndedCapture, ReadSize, ReadStartError, RecordReading};
