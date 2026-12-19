// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VideoCodec {
    H264Baseline,
    H265,
}

impl VideoCodec {
    pub const ALL: [Self; 2] = [Self::H264Baseline, Self::H265];

    #[must_use]
    pub const fn rank(self) -> u8 {
        match self {
            Self::H264Baseline => 1,
            Self::H265 => 2,
        }
    }
}
