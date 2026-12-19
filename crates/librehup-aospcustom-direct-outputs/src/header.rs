// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::num::{NonZeroU32, NonZeroU64};

use librehup_hosted_audio::PcmFormat;

use crate::format::{RingFormatRefusal, channel_layout, sample_encoding};
use crate::memory::OutputMemory;

#[cfg(test)]
mod tests;

pub(crate) const HEADER_BYTES: u64 = 128;
pub(crate) const LAYOUT_VERSION: u32 = 1;
pub(crate) const FRAMES_FROM_MIXER: u32 = 1;
const KNOWN_FLAGS: u32 = FRAMES_FROM_MIXER;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WideField {
    WritePosition,
    ReadPosition,
    DiscardPosition,
    Gain,
}

impl WideField {
    pub(crate) const fn offset(self) -> usize {
        match self {
            Self::WritePosition => 32,
            Self::ReadPosition => 40,
            Self::DiscardPosition => 56,
            Self::Gain => 64,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WordField {
    LayoutVersion,
    HeaderBytes,
    Format,
    SampleRate,
    ChannelMask,
    FrameBytes,
    CapacityFrames,
    Closed,
    WriterFutex,
    Flags,
}

impl WordField {
    pub(crate) const fn offset(self) -> usize {
        match self {
            Self::LayoutVersion => 0,
            Self::HeaderBytes => 4,
            Self::Format => 8,
            Self::SampleRate => 12,
            Self::ChannelMask => 16,
            Self::FrameBytes => 20,
            Self::CapacityFrames => 24,
            Self::Closed => 28,
            Self::WriterFutex => 52,
            Self::Flags => 72,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct FixedFields {
    pub(crate) layout_version: u32,
    pub(crate) header_bytes: u32,
    pub(crate) format: u32,
    pub(crate) sample_rate: u32,
    pub(crate) channel_mask: u32,
    pub(crate) frame_bytes: u32,
    pub(crate) capacity_frames: u32,
    pub(crate) flags: u32,
}

impl FixedFields {
    pub(crate) fn load(memory: &impl OutputMemory) -> Self {
        Self {
            layout_version: memory.word(WordField::LayoutVersion),
            header_bytes: memory.word(WordField::HeaderBytes),
            format: memory.word(WordField::Format),
            sample_rate: memory.word(WordField::SampleRate),
            channel_mask: memory.word(WordField::ChannelMask),
            frame_bytes: memory.word(WordField::FrameBytes),
            capacity_frames: memory.word(WordField::CapacityFrames),
            flags: memory.word(WordField::Flags),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum FrameSource {
    App,
    Mixer,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct RingLayout {
    pub(crate) sample_rate: NonZeroU32,
    pub(crate) frame_bytes: NonZeroU64,
    pub(crate) capacity_frames: NonZeroU64,
    pub(crate) frames_offset: u64,
    pub(crate) frame_source: FrameSource,
    stated: FixedFields,
}

impl RingLayout {
    pub(crate) fn read(fields: FixedFields, mapped_bytes: u64) -> Result<Self, LayoutRefusal> {
        if fields.layout_version != LAYOUT_VERSION {
            return Err(LayoutRefusal::LayoutVersion(fields.layout_version));
        }
        let frames_offset = u64::from(fields.header_bytes);
        if frames_offset < HEADER_BYTES {
            return Err(LayoutRefusal::HeaderBytes(fields.header_bytes));
        }
        let sample_rate = NonZeroU32::new(fields.sample_rate).ok_or(LayoutRefusal::NoSampleRate)?;
        let frame_bytes =
            NonZeroU64::new(u64::from(fields.frame_bytes)).ok_or(LayoutRefusal::NoFrameBytes)?;
        let capacity_frames =
            NonZeroU64::new(u64::from(fields.capacity_frames)).ok_or(LayoutRefusal::NoCapacity)?;
        let fits = capacity_frames
            .get()
            .checked_mul(frame_bytes.get())
            .and_then(|frames| frames.checked_add(frames_offset))
            .is_some_and(|needed| needed <= mapped_bytes);
        if !fits {
            return Err(LayoutRefusal::BeyondMapping {
                capacity_frames: fields.capacity_frames,
                mapped_bytes,
            });
        }
        let frame_source = if fields.flags & FRAMES_FROM_MIXER == 0 {
            FrameSource::App
        } else {
            FrameSource::Mixer
        };
        Ok(Self {
            sample_rate,
            frame_bytes,
            capacity_frames,
            frames_offset,
            frame_source,
            stated: fields,
        })
    }

    pub(crate) fn capacity_bytes(&self) -> NonZeroU64 {
        self.capacity_frames.saturating_mul(self.frame_bytes)
    }

    pub(crate) fn pcm_format(&self) -> Result<PcmFormat, RingFormatRefusal> {
        let stated = self.stated;
        let unknown_flags = stated.flags & !KNOWN_FLAGS;
        if unknown_flags != 0 {
            return Err(RingFormatRefusal::Flags(unknown_flags));
        }
        let encoding =
            sample_encoding(stated.format).ok_or(RingFormatRefusal::Encoding(stated.format))?;
        let channels = channel_layout(stated.channel_mask)
            .ok_or(RingFormatRefusal::ChannelMask(stated.channel_mask))?;
        let format = PcmFormat::new(self.sample_rate.get(), encoding, channels)
            .map_err(RingFormatRefusal::Format)?;
        if format.frame_bytes() != self.frame_bytes.get() {
            return Err(RingFormatRefusal::FrameBytes {
                stated: self.frame_bytes.get(),
                of_format: format.frame_bytes(),
            });
        }
        Ok(format)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LayoutRefusal {
    LayoutVersion(u32),
    HeaderBytes(u32),
    NoSampleRate,
    NoFrameBytes,
    NoCapacity,
    BeyondMapping {
        capacity_frames: u32,
        mapped_bytes: u64,
    },
}

impl Display for LayoutRefusal {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::LayoutVersion(version) => {
                write!(formatter, "librehup does not read ring layout {version}")
            }
            Self::HeaderBytes(bytes) => write!(
                formatter,
                "the frames start at byte {bytes}, inside the ring header"
            ),
            Self::NoSampleRate => formatter.write_str("the ring states no sample rate"),
            Self::NoFrameBytes => formatter.write_str("the ring states frames of no bytes"),
            Self::NoCapacity => formatter.write_str("the ring holds no frames"),
            Self::BeyondMapping {
                capacity_frames,
                mapped_bytes,
            } => write!(
                formatter,
                "a ring of {capacity_frames} frames does not fit its {mapped_bytes} bytes of memory"
            ),
        }
    }
}

impl StdError for LayoutRefusal {}
