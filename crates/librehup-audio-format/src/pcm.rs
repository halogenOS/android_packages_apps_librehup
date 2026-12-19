// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::ops::RangeInclusive;
use std::time::Duration;

use crate::{ChannelLayout, VehicleChannels, frames_in};

#[cfg(test)]
mod tests;

pub const SAMPLE_RATES: RangeInclusive<u32> = 8_000..=192_000;
pub const MAX_CHANNELS: u32 = 8;

const PACKET: Duration = Duration::from_millis(20);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SampleEncoding {
    Pcm16,
    Pcm24Packed,
    Pcm32,
    Pcm8_24,
    Float,
}

impl SampleEncoding {
    pub const ALL: [Self; 5] = [
        Self::Pcm16,
        Self::Pcm24Packed,
        Self::Pcm32,
        Self::Pcm8_24,
        Self::Float,
    ];

    #[must_use]
    pub const fn bytes(self) -> u8 {
        match self {
            Self::Pcm16 => 2,
            Self::Pcm24Packed => 3,
            Self::Pcm32 | Self::Pcm8_24 | Self::Float => 4,
        }
    }

    #[must_use]
    pub const fn precision_bits(self) -> u32 {
        match self {
            Self::Pcm16 => 16,
            Self::Pcm24Packed | Self::Pcm8_24 | Self::Float => 24,
            Self::Pcm32 => 32,
        }
    }

    #[must_use]
    pub const fn converts_exactly_to(self, to: Self) -> bool {
        matches!(
            (self, to),
            (Self::Pcm16, Self::Pcm16 | Self::Pcm24Packed | Self::Pcm32)
                | (Self::Pcm24Packed, Self::Pcm24Packed | Self::Pcm32)
                | (Self::Pcm32, Self::Pcm32)
                | (Self::Pcm8_24, Self::Pcm8_24)
                | (Self::Float, Self::Float)
        )
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PcmFormat {
    pub(crate) sample_rate: u32,
    pub(crate) encoding: SampleEncoding,
    pub(crate) channels: ChannelLayout,
}

impl PcmFormat {
    /// # Errors
    /// Returns an error for a rate or a number of channels that librehup does not play.
    pub fn new(
        sample_rate: u32,
        encoding: SampleEncoding,
        channels: ChannelLayout,
    ) -> Result<Self, FormatRefusal> {
        if !SAMPLE_RATES.contains(&sample_rate) {
            return Err(FormatRefusal::SampleRate(sample_rate));
        }
        if !(1..=MAX_CHANNELS).contains(&channels.count()) {
            return Err(FormatRefusal::ChannelCount(channels.count()));
        }
        Ok(Self {
            sample_rate,
            encoding,
            channels,
        })
    }

    #[must_use]
    pub fn fixed<const SAMPLE_RATE: u32>(
        encoding: SampleEncoding,
        channels: VehicleChannels,
    ) -> Self {
        const {
            assert!(*SAMPLE_RATES.start() <= SAMPLE_RATE && SAMPLE_RATE <= *SAMPLE_RATES.end());
        }
        Self {
            sample_rate: SAMPLE_RATE,
            encoding,
            channels: channels.into(),
        }
    }

    #[must_use]
    pub const fn sample_rate(self) -> u32 {
        self.sample_rate
    }

    #[must_use]
    pub const fn encoding(self) -> SampleEncoding {
        self.encoding
    }

    #[must_use]
    pub const fn channels(self) -> ChannelLayout {
        self.channels
    }

    #[must_use]
    pub const fn with_encoding(self, encoding: SampleEncoding) -> Self {
        Self { encoding, ..self }
    }

    #[must_use]
    pub fn frame_bytes(self) -> u64 {
        u64::from(self.encoding.bytes()) * u64::from(self.channels.count())
    }

    #[must_use]
    pub fn packet_frames(self) -> u64 {
        frames_in(PACKET, self.sample_rate)
    }

    #[must_use]
    pub fn packet_bytes(self) -> u64 {
        self.bytes_in(PACKET)
    }

    #[must_use]
    pub fn bytes_in(self, duration: Duration) -> u64 {
        frames_in(duration, self.sample_rate) * self.frame_bytes()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FormatRefusal {
    SampleRate(u32),
    ChannelCount(u32),
}

impl Display for FormatRefusal {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SampleRate(rate) => {
                write!(
                    formatter,
                    "librehup does not play a sample rate of {rate} Hz"
                )
            }
            Self::ChannelCount(count) => {
                write!(formatter, "librehup does not play {count} channels")
            }
        }
    }
}

impl StdError for FormatRefusal {}
