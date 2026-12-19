// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::num::NonZeroU32;
use std::ops::RangeInclusive;

use librehup_aap_media::{VideoLevel, VideoOffer};

const KEY_FRAME_INTERVAL_SECONDS: u32 = 5;
const MAX_B_FRAMES: u32 = 0;
const LATENCY_FRAMES: u32 = 1;
const PIXELS_PER_BIT: u64 = 4;
const BITS_PER_SECOND: RangeInclusive<u32> = 2_000_000..=20_000_000;
const OPERATING_FRAMES_PER_SECOND: NonZeroU32 = NonZeroU32::MIN.saturating_add(479);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StreamPlan {
    pub frames_per_second: NonZeroU32,
    pub bits_per_second: u32,
    pub level: VideoLevel,
    pub key_frame_interval_seconds: u32,
    pub max_b_frames: u32,
    pub latency_frames: u32,
    pub operating_frames_per_second: NonZeroU32,
}

impl StreamPlan {
    /// # Errors
    /// Returns an error when no level of the codec covers the stream.
    pub fn choose(offer: VideoOffer) -> Result<Self, StreamError> {
        let bits_per_second = bit_rate(offer);
        let level = VideoLevel::lowest_covering(offer, bits_per_second)
            .ok_or(StreamError::NoLevel(offer))?;
        Ok(Self {
            frames_per_second: offer.frames_per_second,
            bits_per_second,
            level,
            key_frame_interval_seconds: KEY_FRAME_INTERVAL_SECONDS,
            max_b_frames: MAX_B_FRAMES,
            latency_frames: LATENCY_FRAMES,
            operating_frames_per_second: OPERATING_FRAMES_PER_SECOND,
        })
    }
}

fn bit_rate(offer: VideoOffer) -> u32 {
    let pixels_per_second = u64::from(offer.frame.width)
        * u64::from(offer.frame.height)
        * u64::from(offer.frames_per_second.get());
    let (lowest, highest) = (*BITS_PER_SECOND.start(), *BITS_PER_SECOND.end());
    u32::try_from(pixels_per_second / PIXELS_PER_BIT)
        .map_or(highest, |bits| bits.clamp(lowest, highest))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StreamError {
    NoLevel(VideoOffer),
}

impl Display for StreamError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoLevel(offer) => write!(
                formatter,
                "no level of {:?} covers a picture of {}x{} at {} frames per second",
                offer.codec, offer.frame.width, offer.frame.height, offer.frames_per_second
            ),
        }
    }
}

impl StdError for StreamError {}
