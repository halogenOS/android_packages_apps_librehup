// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};

use librehup_hosted_audio::{ChannelLayout, ChannelPosition, FormatRefusal, SampleEncoding};

#[cfg(test)]
mod tests;

pub(crate) const PCM_16_BIT: u32 = 0x1;
#[cfg(test)]
pub(crate) const PCM_8_BIT: u32 = 0x2;
pub(crate) const PCM_32_BIT: u32 = 0x3;
pub(crate) const PCM_8_24_BIT: u32 = 0x4;
pub(crate) const PCM_FLOAT: u32 = 0x5;
pub(crate) const PCM_24_BIT_PACKED: u32 = 0x6;
const CHANNEL_COUNT_MAX: u32 = 30;
const CHANNEL_REPRESENTATION_POSITION: u32 = 0;
const CHANNEL_REPRESENTATION_INDEX: u32 = 2;

pub(crate) const fn sample_encoding(format: u32) -> Option<SampleEncoding> {
    match format {
        PCM_16_BIT => Some(SampleEncoding::Pcm16),
        PCM_24_BIT_PACKED => Some(SampleEncoding::Pcm24Packed),
        PCM_32_BIT => Some(SampleEncoding::Pcm32),
        PCM_8_24_BIT => Some(SampleEncoding::Pcm8_24),
        PCM_FLOAT => Some(SampleEncoding::Float),
        _ => None,
    }
}

pub(crate) const fn output_channel_bit(position: ChannelPosition) -> u32 {
    match position {
        ChannelPosition::FrontLeft => 0x1,
        ChannelPosition::FrontRight => 0x2,
        ChannelPosition::FrontCenter => 0x4,
        ChannelPosition::LowFrequency => 0x8,
        ChannelPosition::BackLeft => 0x10,
        ChannelPosition::BackRight => 0x20,
        ChannelPosition::FrontLeftOfCenter => 0x40,
        ChannelPosition::FrontRightOfCenter => 0x80,
        ChannelPosition::BackCenter => 0x100,
        ChannelPosition::SideLeft => 0x200,
        ChannelPosition::SideRight => 0x400,
    }
}

pub(crate) fn channel_layout(mask: u32) -> Option<ChannelLayout> {
    let bits = mask & ((1 << CHANNEL_COUNT_MAX) - 1);
    match mask >> CHANNEL_COUNT_MAX {
        CHANNEL_REPRESENTATION_POSITION => positioned(bits),
        CHANNEL_REPRESENTATION_INDEX => positioned(out_mask_from_count(bits.count_ones())?),
        _ => None,
    }
}

fn positioned(bits: u32) -> Option<ChannelLayout> {
    let positions: Vec<_> = ChannelPosition::ALL
        .into_iter()
        .filter(|position| bits & output_channel_bit(*position) != 0)
        .collect();
    let known = positions
        .iter()
        .fold(0, |known, position| known | output_channel_bit(*position));
    (known == bits).then(|| ChannelLayout::new(positions))
}

const fn out_mask_from_count(count: u32) -> Option<u32> {
    match count {
        1 => Some(0x1),
        2 => Some(0x3),
        3 => Some(0xB),
        4 => Some(0x33),
        5 => Some(0x37),
        6 => Some(0x3F),
        7 => Some(0x13F),
        8 => Some(0x63F),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RingFormatRefusal {
    Flags(u32),
    Encoding(u32),
    ChannelMask(u32),
    Format(FormatRefusal),
    FrameBytes { stated: u64, of_format: u64 },
}

impl Display for RingFormatRefusal {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Flags(flags) => write!(
                formatter,
                "librehup does not read the ring flags {flags:#x}"
            ),
            Self::Encoding(format) => write!(
                formatter,
                "librehup does not play the audio format {format:#x} of the ring"
            ),
            Self::ChannelMask(mask) => write!(
                formatter,
                "librehup does not play the channel mask {mask:#x} of the ring"
            ),
            Self::Format(_) => formatter.write_str("librehup does not play the format of the ring"),
            Self::FrameBytes { stated, of_format } => write!(
                formatter,
                "the ring states frames of {stated} bytes, its format has frames of {of_format}"
            ),
        }
    }
}

impl StdError for RingFormatRefusal {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Format(refusal) => Some(refusal),
            Self::Flags(_) | Self::Encoding(_) | Self::ChannelMask(_) | Self::FrameBytes { .. } => {
                None
            }
        }
    }
}
