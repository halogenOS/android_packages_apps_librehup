// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use jni::sys::jint;
use librehup_hosted_audio::SampleEncoding;

use crate::aosp::constants;

pub(crate) const fn audio_format_encoding(encoding: SampleEncoding) -> Option<jint> {
    match encoding {
        SampleEncoding::Pcm16 => Some(constants::ENCODING_PCM_16BIT),
        SampleEncoding::Pcm24Packed => Some(constants::ENCODING_PCM_24BIT_PACKED),
        SampleEncoding::Pcm32 => Some(constants::ENCODING_PCM_32BIT),
        SampleEncoding::Float => Some(constants::ENCODING_PCM_FLOAT),
        SampleEncoding::Pcm8_24 => None,
    }
}
