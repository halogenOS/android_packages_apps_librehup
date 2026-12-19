// SPDX-License-Identifier: GPL-3.0-only
use librehup_hosted_audio::{
    ChannelLayout, ChannelPosition, SampleEncoding, StreamEnd, VehicleEncoding, VehicleFocus,
};

use crate::aosp::constants;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum OpenRefusalCode {
    UnsupportedFormat,
    Gone,
}

impl OpenRefusalCode {
    pub(crate) const fn code(self) -> i8 {
        match self {
            Self::UnsupportedFormat => constants::REFUSAL_UNSUPPORTED_FORMAT,
            Self::Gone => constants::REFUSAL_GONE,
        }
    }
}

pub(crate) const fn encoding_code(encoding: SampleEncoding) -> Option<i8> {
    match encoding {
        SampleEncoding::Pcm16 => Some(constants::ENCODING_PCM_16),
        SampleEncoding::Pcm24Packed => Some(constants::ENCODING_PCM_24_PACKED),
        SampleEncoding::Pcm32 => Some(constants::ENCODING_PCM_32),
        SampleEncoding::Float => Some(constants::ENCODING_FLOAT),
        SampleEncoding::Pcm8_24 => None,
    }
}

pub(crate) const fn vehicle_encoding_code(encoding: VehicleEncoding) -> i8 {
    match encoding {
        VehicleEncoding::Pcm16 => constants::ENCODING_PCM_16,
        VehicleEncoding::Pcm24Packed => constants::ENCODING_PCM_24_PACKED,
    }
}

pub(crate) fn encoding(code: i8) -> Option<SampleEncoding> {
    SampleEncoding::ALL
        .into_iter()
        .find(|encoding| encoding_code(*encoding) == Some(code))
}

const fn channel_bit(position: ChannelPosition) -> i32 {
    match position {
        ChannelPosition::FrontLeft => constants::CHANNEL_FRONT_LEFT,
        ChannelPosition::FrontRight => constants::CHANNEL_FRONT_RIGHT,
        ChannelPosition::FrontCenter => constants::CHANNEL_FRONT_CENTER,
        ChannelPosition::LowFrequency => constants::CHANNEL_LOW_FREQUENCY,
        ChannelPosition::BackLeft => constants::CHANNEL_BACK_LEFT,
        ChannelPosition::BackRight => constants::CHANNEL_BACK_RIGHT,
        ChannelPosition::FrontLeftOfCenter => constants::CHANNEL_FRONT_LEFT_OF_CENTER,
        ChannelPosition::FrontRightOfCenter => constants::CHANNEL_FRONT_RIGHT_OF_CENTER,
        ChannelPosition::BackCenter => constants::CHANNEL_BACK_CENTER,
        ChannelPosition::SideLeft => constants::CHANNEL_SIDE_LEFT,
        ChannelPosition::SideRight => constants::CHANNEL_SIDE_RIGHT,
    }
}

const _: () = {
    let mut index = 1;
    while index < ChannelPosition::ALL.len() {
        assert!(
            channel_bit(ChannelPosition::ALL[index - 1]) < channel_bit(ChannelPosition::ALL[index])
        );
        index += 1;
    }
};

pub(crate) fn channel_mask(positions: impl IntoIterator<Item = ChannelPosition>) -> i32 {
    positions
        .into_iter()
        .fold(0, |mask, position| mask | channel_bit(position))
}

pub(crate) fn channels(mask: i32) -> Option<ChannelLayout> {
    let positions: Vec<_> = ChannelPosition::ALL
        .into_iter()
        .filter(|position| mask & channel_bit(*position) != 0)
        .collect();
    (channel_mask(positions.iter().copied()) == mask).then(|| ChannelLayout::new(positions))
}

pub(crate) const fn focus_code(focus: VehicleFocus) -> i8 {
    match focus {
        VehicleFocus::Gain => constants::FOCUS_GAIN,
        VehicleFocus::Duck => constants::FOCUS_LOSS_TRANSIENT_CAN_DUCK,
        VehicleFocus::Transient => constants::FOCUS_LOSS_TRANSIENT,
        VehicleFocus::Lost => constants::FOCUS_LOSS,
    }
}

pub(crate) const fn state_code(end: StreamEnd) -> i64 {
    match end {
        StreamEnd::Gone => constants::STATE_GONE,
        StreamEnd::Replaced => constants::STATE_REPLACED,
        StreamEnd::Invalid => constants::STATE_INVALID,
    }
}
