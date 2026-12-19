// SPDX-License-Identifier: GPL-3.0-only
use librehup_aap_media::{H264Level, H265Level, VideoCodec, VideoLevel};
use ndk::media::media_format::MediaFormat;

use super::OptionalKey;
use crate::EncoderPriority;
use crate::validated::ValidatedSettings;

include!(concat!(env!("OUT_DIR"), "/aosp_constants.rs"));

pub(super) struct EncoderNeeds {
    pub(super) codec: VideoCodec,
    pub(super) profile: i32,
    pub(super) level: i32,
    pub(super) width: i32,
    pub(super) height: i32,
    pub(super) frame_rate: i32,
}

impl ValidatedSettings {
    pub(super) const fn codec(&self) -> VideoCodec {
        self.codec
    }

    pub(super) const fn needs(&self) -> EncoderNeeds {
        EncoderNeeds {
            codec: self.codec,
            profile: required_profile(self.codec),
            level: level_value(self.level),
            width: self.width,
            height: self.height,
            frame_rate: self.frame_rate,
        }
    }

    pub(super) fn format(&self, requested: &[OptionalKey]) -> MediaFormat {
        let mut format = MediaFormat::new();
        format.set_str(KEY_MIME, protocol_mime_type(self.codec));
        format.set_i32(KEY_WIDTH, self.width);
        format.set_i32(KEY_HEIGHT, self.height);
        format.set_i32(KEY_COLOR_FORMAT, COLOR_FORMAT_SURFACE);
        format.set_i32(KEY_BIT_RATE, self.bit_rate);
        format.set_i32(KEY_FRAME_RATE, self.frame_rate);
        format.set_i32(KEY_I_FRAME_INTERVAL, self.i_frame_interval);
        format.set_i32(KEY_PROFILE, required_profile(self.codec));
        format.set_i32(KEY_LEVEL, level_value(self.level));
        format.set_i32(KEY_MAX_B_FRAMES, self.max_b_frames);
        format.set_i32(KEY_PRIORITY, priority(self.priority));
        format.set_i32(KEY_LATENCY, self.latency);
        for key in requested {
            match key {
                OptionalKey::OperatingRate => {
                    if let Some(rate) = self.operating_rate {
                        format.set_i32(KEY_OPERATING_RATE, rate);
                    }
                }
                OptionalKey::SyncFrameHeaders => {
                    format.set_i32(KEY_PREPEND_HEADER_TO_SYNC_FRAMES, 1);
                }
            }
        }
        format
    }
}

pub(super) const fn protocol_mime_type(codec: VideoCodec) -> &'static str {
    match codec {
        VideoCodec::H264Baseline => MIME_TYPE_H264,
        VideoCodec::H265 => MIME_TYPE_H265,
    }
}

pub(super) const fn regular_codecs() -> i32 {
    REGULAR_CODECS
}

pub(super) const fn required_profile(codec: VideoCodec) -> i32 {
    match codec {
        VideoCodec::H264Baseline => H264_PROFILE_BASELINE,
        VideoCodec::H265 => H265_PROFILE_MAIN,
    }
}

pub(super) const fn level_value(level: VideoLevel) -> i32 {
    match level {
        VideoLevel::H264(level) => h264_level_value(level),
        VideoLevel::H265MainTier(level) => h265_main_tier_level_value(level),
    }
}

const fn h264_level_value(level: H264Level) -> i32 {
    match level {
        H264Level::Level1 => H264_LEVEL_1,
        H264Level::Level11 => H264_LEVEL_11,
        H264Level::Level12 => H264_LEVEL_12,
        H264Level::Level13 => H264_LEVEL_13,
        H264Level::Level2 => H264_LEVEL_2,
        H264Level::Level21 => H264_LEVEL_21,
        H264Level::Level22 => H264_LEVEL_22,
        H264Level::Level3 => H264_LEVEL_3,
        H264Level::Level31 => H264_LEVEL_31,
        H264Level::Level32 => H264_LEVEL_32,
        H264Level::Level4 => H264_LEVEL_4,
        H264Level::Level41 => H264_LEVEL_41,
        H264Level::Level42 => H264_LEVEL_42,
        H264Level::Level5 => H264_LEVEL_5,
        H264Level::Level51 => H264_LEVEL_51,
        H264Level::Level52 => H264_LEVEL_52,
        H264Level::Level6 => H264_LEVEL_6,
        H264Level::Level61 => H264_LEVEL_61,
        H264Level::Level62 => H264_LEVEL_62,
    }
}

const fn h265_main_tier_level_value(level: H265Level) -> i32 {
    match level {
        H265Level::Level1 => H265_MAIN_TIER_LEVEL_1,
        H265Level::Level2 => H265_MAIN_TIER_LEVEL_2,
        H265Level::Level21 => H265_MAIN_TIER_LEVEL_21,
        H265Level::Level3 => H265_MAIN_TIER_LEVEL_3,
        H265Level::Level31 => H265_MAIN_TIER_LEVEL_31,
        H265Level::Level4 => H265_MAIN_TIER_LEVEL_4,
        H265Level::Level41 => H265_MAIN_TIER_LEVEL_41,
        H265Level::Level5 => H265_MAIN_TIER_LEVEL_5,
        H265Level::Level51 => H265_MAIN_TIER_LEVEL_51,
        H265Level::Level52 => H265_MAIN_TIER_LEVEL_52,
        H265Level::Level6 => H265_MAIN_TIER_LEVEL_6,
        H265Level::Level61 => H265_MAIN_TIER_LEVEL_61,
        H265Level::Level62 => H265_MAIN_TIER_LEVEL_62,
    }
}

pub(super) const fn surface_color_format() -> i32 {
    COLOR_FORMAT_SURFACE
}

pub(super) const fn request_sync_frame() -> &'static str {
    PARAMETER_KEY_REQUEST_SYNC_FRAME
}

pub(super) const fn priority(priority: EncoderPriority) -> i32 {
    match priority {
        EncoderPriority::RealTime => 0,
        EncoderPriority::BestEffort => 1,
    }
}
