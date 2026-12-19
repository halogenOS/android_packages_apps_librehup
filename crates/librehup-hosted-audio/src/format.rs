// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};

use crate::{ChannelLayout, FormatRefusal, Malformed, PcmFormat, SampleEncoding};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SentFormat {
    pub sample_rate: Result<u32, Malformed>,
    pub encoding: Option<SampleEncoding>,
    pub channels: Option<ChannelLayout>,
}

impl From<PcmFormat> for SentFormat {
    fn from(format: PcmFormat) -> Self {
        Self {
            sample_rate: Ok(format.sample_rate()),
            encoding: Some(format.encoding()),
            channels: Some(format.channels()),
        }
    }
}

impl TryFrom<SentFormat> for PcmFormat {
    type Error = SentFormatRefusal;

    fn try_from(sent: SentFormat) -> Result<Self, Self::Error> {
        let sample_rate = sent
            .sample_rate
            .map_err(SentFormatRefusal::MalformedSampleRate)?;
        let encoding = sent.encoding.ok_or(SentFormatRefusal::UnknownEncoding)?;
        let channels = sent.channels.ok_or(SentFormatRefusal::UnknownChannel)?;
        Self::new(sample_rate, encoding, channels).map_err(SentFormatRefusal::Format)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SentFormatRefusal {
    Format(FormatRefusal),
    MalformedSampleRate(Malformed),
    UnknownEncoding,
    UnknownChannel,
}

impl Display for SentFormatRefusal {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Format(_) => "librehup does not play the format",
            Self::MalformedSampleRate(_) => "the sample rate lies outside the contract",
            Self::UnknownEncoding => "librehup does not know the encoding",
            Self::UnknownChannel => "librehup does not know a channel of the layout",
        })
    }
}

impl StdError for SentFormatRefusal {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Format(refusal) => Some(refusal),
            Self::MalformedSampleRate(malformed) => Some(malformed),
            Self::UnknownEncoding | Self::UnknownChannel => None,
        }
    }
}
