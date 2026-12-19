// SPDX-License-Identifier: GPL-3.0-only
use crate::{ChannelLayout, ChannelPosition, FormatRefusal, PcmFormat, SampleEncoding};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VehicleEncoding {
    Pcm16,
    Pcm24Packed,
}

impl VehicleEncoding {
    #[must_use]
    pub fn bytes(self) -> u8 {
        SampleEncoding::from(self).bytes()
    }
}

impl From<VehicleEncoding> for SampleEncoding {
    fn from(encoding: VehicleEncoding) -> Self {
        match encoding {
            VehicleEncoding::Pcm16 => Self::Pcm16,
            VehicleEncoding::Pcm24Packed => Self::Pcm24Packed,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VehicleChannels {
    Mono,
    Stereo,
}

impl VehicleChannels {
    #[must_use]
    pub const fn samples_per_frame(self) -> usize {
        match self {
            Self::Mono => 1,
            Self::Stereo => 2,
        }
    }
}

impl From<VehicleChannels> for ChannelLayout {
    fn from(channels: VehicleChannels) -> Self {
        match channels {
            VehicleChannels::Mono => Self::new([ChannelPosition::FrontLeft]),
            VehicleChannels::Stereo => {
                Self::new([ChannelPosition::FrontLeft, ChannelPosition::FrontRight])
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct VehicleFormat {
    sample_rate: u32,
    encoding: VehicleEncoding,
    channels: VehicleChannels,
    packet_frames: u16,
}

impl VehicleFormat {
    /// # Errors
    /// Returns an error for a rate that librehup does not play.
    pub fn new(
        sample_rate: u32,
        encoding: VehicleEncoding,
        channels: VehicleChannels,
    ) -> Result<Self, FormatRefusal> {
        let pcm = PcmFormat::new(sample_rate, encoding.into(), channels.into())?;
        let packet_frames = u16::try_from(pcm.packet_frames())
            .map_err(|_| FormatRefusal::SampleRate(sample_rate))?;
        Ok(Self {
            sample_rate,
            encoding,
            channels,
            packet_frames,
        })
    }

    #[must_use]
    pub fn pcm(self) -> PcmFormat {
        PcmFormat {
            sample_rate: self.sample_rate,
            encoding: self.encoding.into(),
            channels: self.channels.into(),
        }
    }

    #[must_use]
    pub const fn sample_rate(self) -> u32 {
        self.sample_rate
    }

    #[must_use]
    pub const fn encoding(self) -> VehicleEncoding {
        self.encoding
    }

    #[must_use]
    pub const fn channels(self) -> VehicleChannels {
        self.channels
    }

    #[must_use]
    pub fn samples_in_packet(self) -> usize {
        usize::from(self.packet_frames) * self.channels.samples_per_frame()
    }

    #[must_use]
    pub fn bytes_in_packet(self) -> usize {
        self.samples_in_packet() * usize::from(self.encoding.bytes())
    }
}
