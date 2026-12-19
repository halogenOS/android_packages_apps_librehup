// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::num::NonZeroU32;

use crate::wire::{FRAME_RATES, RESOLUTIONS};
use crate::{Size, VideoCodec};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct VideoOffer {
    pub codec: VideoCodec,
    pub frame: Size,
    pub frames_per_second: NonZeroU32,
}

impl VideoOffer {
    pub fn every() -> impl Iterator<Item = Self> {
        VideoCodec::ALL.into_iter().flat_map(|codec| {
            RESOLUTIONS.into_iter().flat_map(move |(_, frame)| {
                FRAME_RATES
                    .into_iter()
                    .map(move |(_, frames_per_second)| Self {
                        codec,
                        frame,
                        frames_per_second,
                    })
            })
        })
    }
}
