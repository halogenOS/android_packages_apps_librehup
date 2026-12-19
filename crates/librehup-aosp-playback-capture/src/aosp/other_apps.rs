// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::num::TryFromIntError;

use jni::Env;
use jni::sys::jint;
use librehup_hosted_audio::{
    ChannelLayout, PcmFormat, SampleEncoding, VehicleAudioChannel, VehicleChannels, VehicleFormat,
};

use crate::aosp::audio_format::audio_format_encoding;
use crate::aosp::constants;
use crate::aosp::java::{AudioFormat, AudioFormatBuilder};

#[must_use]
pub const fn other_apps_usages(channel: VehicleAudioChannel) -> &'static [jint] {
    match channel {
        VehicleAudioChannel::Media => &[
            constants::USAGE_MEDIA,
            constants::USAGE_GAME,
            constants::USAGE_UNKNOWN,
        ],
        VehicleAudioChannel::Guidance => &[
            constants::USAGE_ASSISTANCE_NAVIGATION_GUIDANCE,
            constants::USAGE_ASSISTANT,
        ],
        VehicleAudioChannel::System => &[
            constants::USAGE_NOTIFICATION,
            constants::USAGE_ASSISTANCE_SONIFICATION,
        ],
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct OutputFormatCodes {
    pub sample_rate: jint,
    pub encoding: jint,
    pub channel_mask: jint,
}

impl OutputFormatCodes {
    /// # Errors
    /// Returns a JNI error when building the platform `AudioFormat` fails.
    pub fn build_audio_format<'local>(
        self,
        env: &mut Env<'local>,
    ) -> jni::errors::Result<AudioFormat<'local>> {
        AudioFormatBuilder::new(env)?
            .set_sample_rate(env, self.sample_rate)?
            .set_encoding(env, self.encoding)?
            .set_channel_mask(env, self.channel_mask)?
            .build(env)
    }
}

impl TryFrom<PcmFormat> for OutputFormatCodes {
    type Error = OutputFormatRefusal;

    fn try_from(pcm: PcmFormat) -> Result<Self, Self::Error> {
        let channels = [VehicleChannels::Mono, VehicleChannels::Stereo]
            .into_iter()
            .find(|channels| ChannelLayout::from(*channels) == pcm.channels())
            .ok_or(OutputFormatRefusal::Channels(pcm.channels()))?;
        Ok(Self {
            sample_rate: jint::try_from(pcm.sample_rate())
                .map_err(OutputFormatRefusal::SampleRate)?,
            encoding: audio_format_encoding(pcm.encoding())
                .ok_or(OutputFormatRefusal::Encoding(pcm.encoding()))?,
            channel_mask: match channels {
                VehicleChannels::Mono => constants::CHANNEL_OUT_MONO,
                VehicleChannels::Stereo => constants::CHANNEL_OUT_STEREO,
            },
        })
    }
}

impl TryFrom<VehicleFormat> for OutputFormatCodes {
    type Error = OutputFormatRefusal;

    fn try_from(vehicle: VehicleFormat) -> Result<Self, Self::Error> {
        Self::try_from(vehicle.pcm())
    }
}

#[derive(Debug)]
pub enum OutputFormatRefusal {
    SampleRate(TryFromIntError),
    Encoding(SampleEncoding),
    Channels(ChannelLayout),
}

impl Display for OutputFormatRefusal {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::SampleRate(_) => "the rate does not fit a Java int",
            Self::Encoding(_) => "an output cannot take the encoding",
            Self::Channels(_) => "an output of other apps takes only mono or stereo",
        })
    }
}

impl StdError for OutputFormatRefusal {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::SampleRate(error) => Some(error),
            Self::Encoding(_) | Self::Channels(_) => None,
        }
    }
}
