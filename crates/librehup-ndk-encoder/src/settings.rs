// SPDX-License-Identifier: GPL-3.0-only
use librehup_aap_media::{Size, VideoCodec, VideoLevel};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EncoderPriority {
    RealTime,
    BestEffort,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StartupFrameRect {
    pub left: u32,
    pub top: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct EncoderSettings {
    pub level: VideoLevel,
    pub size: Size,
    pub frames_per_second: u32,
    pub bits_per_second: u32,
    pub i_frame_interval_seconds: u32,
    pub max_b_frames: u32,
    pub priority: EncoderPriority,
    pub latency: u32,
    pub operating_frames_per_second: u32,
}

impl EncoderSettings {
    #[must_use]
    pub const fn codec(&self) -> VideoCodec {
        self.level.codec()
    }
}
