// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

mod audio;
mod audio_kind;
mod display;
mod registration;
mod stream;
#[cfg(test)]
mod tests;
mod video;
mod video_codec;
mod video_error;
mod video_level;
mod video_offer;
mod wire;

pub use audio::{
    AudioDisableReason, AudioEvent, AudioFocus, AudioFormat, AudioSink, AudioSinkKind,
};
pub use audio_kind::{
    AudioSinkCommand, AudioSinkEvent, GuidanceAudio, MediaAudio, SinkKind, SystemAudio,
};
pub use display::{CornerRadii, Display, Insets, PixelAspectRatio, Rect, Size, Theme};
pub use registration::MediaRegistration;
pub use stream::{MediaError, Writability};
pub use video::{UiConfigRejection, VideoCommand, VideoEvent, VideoFocusMode, VideoSink};
pub use video_codec::VideoCodec;
pub use video_error::{NoVideoSink, VideoError};
pub use video_level::{H264Level, H265Level, VideoLevel};
pub use video_offer::VideoOffer;

pub use audio::AudioCommand;
