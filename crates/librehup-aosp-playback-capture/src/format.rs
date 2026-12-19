// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_hosted_audio::{PcmFormat, SampleEncoding, VehicleChannels};

const CAPTURE_SAMPLE_RATE: u32 = 48_000;

#[must_use]
pub fn capture_format() -> PcmFormat {
    PcmFormat::fixed::<CAPTURE_SAMPLE_RATE>(SampleEncoding::Pcm16, VehicleChannels::Stereo)
}
