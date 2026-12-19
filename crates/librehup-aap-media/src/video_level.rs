// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use crate::{VideoCodec, VideoOffer};

#[cfg(test)]
mod tests;

const MACROBLOCK_SIDE: u32 = 16;
const SQUARED_SIDE_FACTOR: u64 = 8;
const BITS_PER_TABLE_UNIT: u64 = 1_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum H264Level {
    Level1,
    Level11,
    Level12,
    Level13,
    Level2,
    Level21,
    Level22,
    Level3,
    Level31,
    Level32,
    Level4,
    Level41,
    Level42,
    Level5,
    Level51,
    Level52,
    Level6,
    Level61,
    Level62,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum H265Level {
    Level1,
    Level2,
    Level21,
    Level3,
    Level31,
    Level4,
    Level41,
    Level5,
    Level51,
    Level52,
    Level6,
    Level61,
    Level62,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VideoLevel {
    H264(H264Level),
    H265MainTier(H265Level),
}

impl VideoLevel {
    #[must_use]
    pub const fn codec(self) -> VideoCodec {
        match self {
            Self::H264(_) => VideoCodec::H264Baseline,
            Self::H265MainTier(_) => VideoCodec::H265,
        }
    }

    #[must_use]
    pub fn lowest_covering(offer: VideoOffer, bits_per_second: u32) -> Option<Self> {
        match offer.codec {
            VideoCodec::H264Baseline => (H264Level::ALL.into_iter())
                .filter(|level| level.limits().cover(offer, bits_per_second))
                .min_by_key(|level| level.level_idc())
                .map(Self::H264),
            VideoCodec::H265 => (H265Level::ALL.into_iter())
                .filter(|level| level.main_tier_limits().cover(offer, bits_per_second))
                .min_by_key(|level| level.general_level_idc())
                .map(Self::H265MainTier),
        }
    }
}

struct H264Limits {
    macroblocks_per_second: u64,
    frame_macroblocks: u64,
    bit_rate: u64,
}

impl H264Limits {
    fn cover(&self, offer: VideoOffer, bits_per_second: u32) -> bool {
        let across = u64::from(offer.frame.width.div_ceil(MACROBLOCK_SIDE));
        let down = u64::from(offer.frame.height.div_ceil(MACROBLOCK_SIDE));
        let frame = across * down;
        frame <= self.frame_macroblocks
            && across.max(down).pow(2) <= SQUARED_SIDE_FACTOR * self.frame_macroblocks
            && frame * u64::from(offer.frames_per_second.get()) <= self.macroblocks_per_second
            && u64::from(bits_per_second) <= self.bit_rate * BITS_PER_TABLE_UNIT
    }
}

struct H265Limits {
    luma_picture_samples: u64,
    luma_samples_per_second: u64,
    bit_rate: u64,
}

impl H265Limits {
    fn cover(&self, offer: VideoOffer, bits_per_second: u32) -> bool {
        let (width, height) = (offer.frame.width, offer.frame.height);
        let picture = u64::from(width) * u64::from(height);
        picture <= self.luma_picture_samples
            && u64::from(width.max(height)).pow(2)
                <= SQUARED_SIDE_FACTOR * self.luma_picture_samples
            && picture * u64::from(offer.frames_per_second.get()) <= self.luma_samples_per_second
            && u64::from(bits_per_second) <= self.bit_rate * BITS_PER_TABLE_UNIT
    }
}

impl H264Level {
    pub const ALL: [Self; 19] = [
        Self::Level1,
        Self::Level11,
        Self::Level12,
        Self::Level13,
        Self::Level2,
        Self::Level21,
        Self::Level22,
        Self::Level3,
        Self::Level31,
        Self::Level32,
        Self::Level4,
        Self::Level41,
        Self::Level42,
        Self::Level5,
        Self::Level51,
        Self::Level52,
        Self::Level6,
        Self::Level61,
        Self::Level62,
    ];

    const fn level_idc(self) -> u8 {
        match self {
            Self::Level1 => 10,
            Self::Level11 => 11,
            Self::Level12 => 12,
            Self::Level13 => 13,
            Self::Level2 => 20,
            Self::Level21 => 21,
            Self::Level22 => 22,
            Self::Level3 => 30,
            Self::Level31 => 31,
            Self::Level32 => 32,
            Self::Level4 => 40,
            Self::Level41 => 41,
            Self::Level42 => 42,
            Self::Level5 => 50,
            Self::Level51 => 51,
            Self::Level52 => 52,
            Self::Level6 => 60,
            Self::Level61 => 61,
            Self::Level62 => 62,
        }
    }

    const fn limits(self) -> H264Limits {
        let (macroblocks_per_second, frame_macroblocks, bit_rate) = match self {
            Self::Level1 => (1_485, 99, 64),
            Self::Level11 => (3_000, 396, 192),
            Self::Level12 => (6_000, 396, 384),
            Self::Level13 => (11_880, 396, 768),
            Self::Level2 => (11_880, 396, 2_000),
            Self::Level21 => (19_800, 792, 4_000),
            Self::Level22 => (20_250, 1_620, 4_000),
            Self::Level3 => (40_500, 1_620, 10_000),
            Self::Level31 => (108_000, 3_600, 14_000),
            Self::Level32 => (216_000, 5_120, 20_000),
            Self::Level4 => (245_760, 8_192, 20_000),
            Self::Level41 => (245_760, 8_192, 50_000),
            Self::Level42 => (522_240, 8_704, 50_000),
            Self::Level5 => (589_824, 22_080, 135_000),
            Self::Level51 => (983_040, 36_864, 240_000),
            Self::Level52 => (2_073_600, 36_864, 240_000),
            Self::Level6 => (4_177_920, 139_264, 240_000),
            Self::Level61 => (8_355_840, 139_264, 480_000),
            Self::Level62 => (16_711_680, 139_264, 800_000),
        };
        H264Limits {
            macroblocks_per_second,
            frame_macroblocks,
            bit_rate,
        }
    }
}

impl H265Level {
    pub const ALL: [Self; 13] = [
        Self::Level1,
        Self::Level2,
        Self::Level21,
        Self::Level3,
        Self::Level31,
        Self::Level4,
        Self::Level41,
        Self::Level5,
        Self::Level51,
        Self::Level52,
        Self::Level6,
        Self::Level61,
        Self::Level62,
    ];

    const fn general_level_idc(self) -> u8 {
        match self {
            Self::Level1 => 30,
            Self::Level2 => 60,
            Self::Level21 => 63,
            Self::Level3 => 90,
            Self::Level31 => 93,
            Self::Level4 => 120,
            Self::Level41 => 123,
            Self::Level5 => 150,
            Self::Level51 => 153,
            Self::Level52 => 156,
            Self::Level6 => 180,
            Self::Level61 => 183,
            Self::Level62 => 186,
        }
    }

    const fn main_tier_limits(self) -> H265Limits {
        let (luma_picture_samples, luma_samples_per_second, bit_rate) = match self {
            Self::Level1 => (36_864, 552_960, 128),
            Self::Level2 => (122_880, 3_686_400, 1_500),
            Self::Level21 => (245_760, 7_372_800, 3_000),
            Self::Level3 => (552_960, 16_588_800, 6_000),
            Self::Level31 => (983_040, 33_177_600, 10_000),
            Self::Level4 => (2_228_224, 66_846_720, 12_000),
            Self::Level41 => (2_228_224, 133_693_440, 20_000),
            Self::Level5 => (8_912_896, 267_386_880, 25_000),
            Self::Level51 => (8_912_896, 534_773_760, 40_000),
            Self::Level52 => (8_912_896, 1_069_547_520, 60_000),
            Self::Level6 => (35_651_584, 1_069_547_520, 60_000),
            Self::Level61 => (35_651_584, 2_139_095_040, 120_000),
            Self::Level62 => (35_651_584, 4_278_190_080, 240_000),
        };
        H265Limits {
            luma_picture_samples,
            luma_samples_per_second,
            bit_rate,
        }
    }
}
