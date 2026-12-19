// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::num::TryFromIntError;

use librehup_aap_media::{VideoCodec, VideoLevel};

use crate::{EncoderPriority, EncoderSettings};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Setting {
    Width,
    Height,
    FrameRate,
    BitRate,
    IFrameInterval,
    MaxBFrames,
    Latency,
    OperatingRate,
}

#[derive(Debug, Eq, PartialEq)]
pub enum SettingsError {
    NotRepresentable {
        setting: Setting,
        source: TryFromIntError,
    },
}

impl Display for SettingsError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotRepresentable { setting, .. } => {
                write!(
                    formatter,
                    "video encoder {setting:?} exceeds the NDK integer field"
                )
            }
        }
    }
}

impl StdError for SettingsError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::NotRepresentable { source, .. } => Some(source),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ValidatedSettings {
    pub(crate) codec: VideoCodec,
    pub(crate) level: VideoLevel,
    pub(crate) width: i32,
    pub(crate) height: i32,
    pub(crate) frame_rate: i32,
    pub(crate) bit_rate: i32,
    pub(crate) i_frame_interval: i32,
    pub(crate) max_b_frames: i32,
    pub(crate) priority: EncoderPriority,
    pub(crate) latency: i32,
    pub(crate) operating_rate: Option<i32>,
}

impl TryFrom<&EncoderSettings> for ValidatedSettings {
    type Error = SettingsError;

    fn try_from(settings: &EncoderSettings) -> Result<Self, Self::Error> {
        Ok(Self {
            codec: settings.codec(),
            level: settings.level,
            width: representable(Setting::Width, settings.size.width)?,
            height: representable(Setting::Height, settings.size.height)?,
            frame_rate: representable(Setting::FrameRate, settings.frames_per_second)?,
            bit_rate: representable(Setting::BitRate, settings.bits_per_second)?,
            i_frame_interval: representable(
                Setting::IFrameInterval,
                settings.i_frame_interval_seconds,
            )?,
            max_b_frames: representable(Setting::MaxBFrames, settings.max_b_frames)?,
            priority: settings.priority,
            latency: representable(Setting::Latency, settings.latency)?,
            operating_rate: Some(representable(
                Setting::OperatingRate,
                settings.operating_frames_per_second,
            )?),
        })
    }
}

impl ValidatedSettings {
    #[must_use]
    pub(crate) fn with_max_operating_rate(mut self, max_supported_fps: Option<i32>) -> Self {
        self.operating_rate = self
            .operating_rate
            .and_then(|requested| clamp_operating_rate(requested, max_supported_fps));
        self
    }
}

#[must_use]
pub(crate) fn floor_supported_fps(upper: f64) -> Option<i32> {
    if !upper.is_finite() || upper < 1.0 {
        return None;
    }
    if upper >= f64::from(i32::MAX) {
        return Some(i32::MAX);
    }
    let bits = upper.floor().to_bits();
    let exponent = ((bits >> 52) & 0x7ff).checked_sub(1023)?;
    let significand = (bits & ((1_u64 << 52) - 1)) | (1_u64 << 52);
    let shift = 52_u64.checked_sub(exponent)?;
    i32::try_from(significand >> shift).ok()
}

#[must_use]
pub(crate) fn clamp_operating_rate(requested: i32, max_supported_fps: Option<i32>) -> Option<i32> {
    let limit = max_supported_fps?.max(1);
    Some(requested.min(limit).max(1))
}

fn representable(setting: Setting, value: u32) -> Result<i32, SettingsError> {
    i32::try_from(value).map_err(|source| SettingsError::NotRepresentable { setting, source })
}

#[cfg(test)]
mod tests {
    use librehup_aap_media::{H264Level, Size, VideoCodec, VideoLevel};

    use super::{
        Setting, SettingsError, ValidatedSettings, clamp_operating_rate, floor_supported_fps,
    };
    use crate::{EncoderPriority, EncoderSettings};

    fn settings() -> EncoderSettings {
        EncoderSettings {
            level: VideoLevel::H264(H264Level::Level32),
            size: Size {
                width: 1280,
                height: 720,
            },
            frames_per_second: 60,
            bits_per_second: 8_000_000,
            i_frame_interval_seconds: 5,
            max_b_frames: 0,
            priority: EncoderPriority::RealTime,
            latency: 1,
            operating_frames_per_second: 480,
        }
    }

    #[test]
    fn valid_settings_reach_the_encoder_as_ndk_integers() {
        assert_eq!(
            ValidatedSettings::try_from(&settings()),
            Ok(ValidatedSettings {
                codec: VideoCodec::H264Baseline,
                level: VideoLevel::H264(H264Level::Level32),
                width: 1280,
                height: 720,
                frame_rate: 60,
                bit_rate: 8_000_000,
                i_frame_interval: 5,
                max_b_frames: 0,
                priority: EncoderPriority::RealTime,
                latency: 1,
                operating_rate: Some(480),
            })
        );
    }

    #[test]
    fn a_setting_beyond_the_ndk_integer_field_is_refused() {
        let mut unrepresentable = settings();
        unrepresentable.bits_per_second = u32::MAX;

        assert!(matches!(
            ValidatedSettings::try_from(&unrepresentable),
            Err(SettingsError::NotRepresentable {
                setting: Setting::BitRate,
                ..
            })
        ));
    }

    #[test]
    fn operating_rate_clamps_to_codec_ceiling_and_omits_when_unknown() {
        assert_eq!(floor_supported_fps(1.0), Some(1));
        assert_eq!(floor_supported_fps(1.9), Some(1));
        assert_eq!(floor_supported_fps(120.0), Some(120));
        assert_eq!(floor_supported_fps(119.9), Some(119));
        assert_eq!(floor_supported_fps(960.0), Some(960));
        assert_eq!(
            floor_supported_fps(f64::from(i32::MAX - 1)),
            Some(i32::MAX - 1)
        );
        assert_eq!(floor_supported_fps(f64::from(i32::MAX)), Some(i32::MAX));
        assert_eq!(floor_supported_fps(0.999), None);
        assert_eq!(floor_supported_fps(0.0), None);
        assert_eq!(floor_supported_fps(-60.0), None);
        assert_eq!(floor_supported_fps(f64::NAN), None);
        assert_eq!(floor_supported_fps(f64::INFINITY), None);
        assert_eq!(floor_supported_fps(f64::NEG_INFINITY), None);
        assert_eq!(floor_supported_fps(1e20), Some(i32::MAX));

        assert_eq!(
            clamp_operating_rate(480, floor_supported_fps(120.0)),
            Some(120)
        );
        assert_eq!(
            clamp_operating_rate(480, floor_supported_fps(119.9)),
            Some(119)
        );
        assert_eq!(
            clamp_operating_rate(480, floor_supported_fps(960.0)),
            Some(480)
        );
        assert_eq!(
            clamp_operating_rate(480, floor_supported_fps(30.0)),
            Some(30)
        );
        assert_eq!(clamp_operating_rate(480, None), None);

        let Ok(validated) = ValidatedSettings::try_from(&settings()) else {
            panic!("sample encoder settings must validate");
        };
        assert_eq!(
            validated
                .with_max_operating_rate(floor_supported_fps(120.0))
                .operating_rate,
            Some(120)
        );
        assert_eq!(validated.with_max_operating_rate(None).operating_rate, None);
    }
}
