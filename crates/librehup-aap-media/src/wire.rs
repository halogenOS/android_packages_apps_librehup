// SPDX-License-Identifier: GPL-3.0-only
use std::num::NonZeroU32;

use crate::{Size, VideoCodec};

pub(crate) const MEDIA_DATA: u16 = 0;
pub(crate) const MEDIA_CONFIGURATION: u16 = 1;
pub(crate) const SETUP: u16 = 0x8000;
pub(crate) const START: u16 = 0x8001;
pub(crate) const STOP: u16 = 0x8002;
pub(crate) const CONFIG: u16 = 0x8003;
pub(crate) const ACK: u16 = 0x8004;
pub(crate) const VIDEO_FOCUS_REQUEST: u16 = 0x8007;
pub(crate) const VIDEO_FOCUS: u16 = 0x8008;
pub(crate) const UPDATE_UI_CONFIG_REQUEST: u16 = 0x8009;
pub(crate) const UPDATE_UI_CONFIG_REPLY: u16 = 0x800a;
pub(crate) const AUDIO_UNDERFLOW: u16 = 0x800b;

pub(crate) const RESOLUTIONS: [(i32, Size); 3] = [
    (
        1,
        Size {
            width: 800,
            height: 480,
        },
    ),
    (
        2,
        Size {
            width: 1280,
            height: 720,
        },
    ),
    (
        3,
        Size {
            width: 1920,
            height: 1080,
        },
    ),
];

pub(crate) const FRAME_RATES: [(i32, NonZeroU32); 2] = [
    (1, NonZeroU32::MIN.saturating_add(59)),
    (2, NonZeroU32::MIN.saturating_add(29)),
];

pub(crate) fn frame_of(resolution: i32) -> Option<Size> {
    RESOLUTIONS
        .into_iter()
        .find_map(|(value, frame)| (value == resolution).then_some(frame))
}

pub(crate) fn frames_per_second_of(frame_rate: i32) -> Option<NonZeroU32> {
    FRAME_RATES
        .into_iter()
        .find_map(|(value, frames)| (value == frame_rate).then_some(frames))
}

pub(crate) fn codec_of(value: i32) -> Option<VideoCodec> {
    VideoCodec::ALL
        .into_iter()
        .find(|codec| codec_value(*codec) == value)
}

pub(crate) const fn codec_value(codec: VideoCodec) -> i32 {
    match codec {
        VideoCodec::H264Baseline => 3,
        VideoCodec::H265 => 7,
    }
}

#[derive(Clone, PartialEq, prost::Message)]
pub(crate) struct Channel {
    #[prost(message, optional, tag = "3")]
    pub output: Option<Output>,
}

#[derive(Clone, PartialEq, prost::Message)]
pub(crate) struct Output {
    #[prost(int32, optional, tag = "1")]
    pub codec: Option<i32>,
    #[prost(int32, required, tag = "2")]
    pub audio_type: i32,
    #[prost(message, repeated, tag = "3")]
    pub audio: Vec<AudioConfiguration>,
    #[prost(message, repeated, tag = "4")]
    pub video: Vec<VideoConfiguration>,
    #[prost(uint32, optional, tag = "6")]
    pub display_id: Option<u32>,
    #[prost(int32, optional, tag = "7")]
    pub display_type: Option<i32>,
}

#[derive(Clone, Copy, PartialEq, prost::Message)]
pub(crate) struct AudioConfiguration {
    #[prost(uint32, required, tag = "1")]
    pub sample_rate: u32,
    #[prost(uint32, required, tag = "2")]
    pub bit_depth: u32,
    #[prost(uint32, required, tag = "3")]
    pub channels: u32,
}

#[derive(Clone, PartialEq, prost::Message)]
pub(crate) struct VideoConfiguration {
    #[prost(int32, required, tag = "1")]
    pub resolution: i32,
    #[prost(int32, required, tag = "2")]
    pub frame_rate: i32,
    #[prost(uint32, required, tag = "3")]
    pub margin_width: u32,
    #[prost(uint32, required, tag = "4")]
    pub margin_height: u32,
    #[prost(uint32, required, tag = "5")]
    pub density: u32,
    #[prost(uint32, optional, tag = "8")]
    pub pixel_aspect_ratio_e4: Option<u32>,
    #[prost(int32, optional, tag = "10")]
    pub codec: Option<i32>,
    #[prost(message, optional, tag = "11")]
    pub ui_config: Option<UiConfig>,
}

#[derive(Clone, PartialEq, prost::Message)]
pub(crate) struct UiConfig {
    #[prost(message, optional, tag = "1")]
    pub margins: Option<Insets>,
    #[prost(message, optional, tag = "2")]
    pub content_insets: Option<Insets>,
    #[prost(message, optional, tag = "3")]
    pub stable_content_insets: Option<Insets>,
    #[prost(int32, optional, tag = "4")]
    pub theme: Option<i32>,
    #[prost(int32, repeated, packed = "false", tag = "5")]
    pub elements_shown_by_receiver: Vec<i32>,
    #[prost(message, repeated, tag = "6")]
    pub resize_actions: Vec<ResizeAction>,
    #[prost(message, repeated, tag = "7")]
    pub cutouts: Vec<Cutout>,
    #[prost(message, optional, tag = "8")]
    pub blended_ui: Option<BlendedUi>,
}

#[derive(Clone, Copy, PartialEq, prost::Message)]
pub(crate) struct Insets {
    #[prost(uint32, optional, tag = "1")]
    pub top: Option<u32>,
    #[prost(uint32, optional, tag = "2")]
    pub bottom: Option<u32>,
    #[prost(uint32, optional, tag = "3")]
    pub left: Option<u32>,
    #[prost(uint32, optional, tag = "4")]
    pub right: Option<u32>,
}

#[derive(Clone, Copy, PartialEq, prost::Message)]
pub(crate) struct ResizeAction {
    #[prost(int32, optional, tag = "1")]
    pub action: Option<i32>,
}

#[derive(Clone, Copy, PartialEq, prost::Message)]
pub(crate) struct Cutout {
    #[prost(message, optional, tag = "1")]
    pub bounds: Option<Insets>,
}

#[derive(Clone, PartialEq, prost::Message)]
pub(crate) struct BlendedUi {
    #[prost(message, optional, tag = "1")]
    pub corner_radii: Option<CornerRadii>,
    #[prost(message, repeated, tag = "2")]
    pub native_elements: Vec<NativeElement>,
}

#[derive(Clone, Copy, PartialEq, prost::Message)]
pub(crate) struct CornerRadii {
    #[prost(uint32, optional, tag = "1")]
    pub top_left: Option<u32>,
    #[prost(uint32, optional, tag = "2")]
    pub top_right: Option<u32>,
    #[prost(uint32, optional, tag = "3")]
    pub bottom_left: Option<u32>,
    #[prost(uint32, optional, tag = "4")]
    pub bottom_right: Option<u32>,
}

#[derive(Clone, Copy, PartialEq, prost::Message)]
pub(crate) struct NativeElement {
    #[prost(message, optional, tag = "1")]
    pub bounds: Option<Insets>,
    #[prost(int32, optional, tag = "2")]
    pub kind: Option<i32>,
}

#[derive(Clone, PartialEq, prost::Message)]
pub(crate) struct UpdateUiConfig {
    #[prost(message, optional, tag = "1")]
    pub ui_config: Option<UiConfig>,
}

#[derive(Clone, Copy, PartialEq, prost::Message)]
pub(crate) struct Setup {
    #[prost(int32, required, tag = "1")]
    pub codec: i32,
}

#[derive(Clone, PartialEq, prost::Message)]
pub(crate) struct Config {
    #[prost(int32, required, tag = "1")]
    pub status: i32,
    #[prost(uint32, optional, tag = "2")]
    pub max_unacked: Option<u32>,
    #[prost(uint32, repeated, packed = "false", tag = "3")]
    pub configurations: Vec<u32>,
}

#[derive(Clone, Copy, PartialEq, prost::Message)]
pub(crate) struct Start {
    #[prost(int32, required, tag = "1")]
    pub session: i32,
    #[prost(uint32, required, tag = "2")]
    pub configuration: u32,
}

#[derive(Clone, PartialEq, prost::Message)]
pub(crate) struct Ack {
    #[prost(int32, required, tag = "1")]
    pub session: i32,
    #[prost(uint32, optional, tag = "2")]
    pub count: Option<u32>,
}

#[derive(Clone, Copy, PartialEq, prost::Message)]
pub(crate) struct VideoFocusRequest {
    #[prost(int32, required, tag = "2")]
    pub mode: i32,
}

#[derive(Clone, Copy, PartialEq, prost::Message)]
pub(crate) struct VideoFocus {
    #[prost(int32, required, tag = "1")]
    pub mode: i32,
    #[prost(bool, optional, tag = "2")]
    pub unsolicited: Option<bool>,
}
