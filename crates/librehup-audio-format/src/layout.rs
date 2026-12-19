// SPDX-License-Identifier: GPL-3.0-only

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ChannelPosition {
    FrontLeft,
    FrontRight,
    FrontCenter,
    LowFrequency,
    BackLeft,
    BackRight,
    FrontLeftOfCenter,
    FrontRightOfCenter,
    BackCenter,
    SideLeft,
    SideRight,
}

impl ChannelPosition {
    pub const ALL: [Self; 11] = [
        Self::FrontLeft,
        Self::FrontRight,
        Self::FrontCenter,
        Self::LowFrequency,
        Self::BackLeft,
        Self::BackRight,
        Self::FrontLeftOfCenter,
        Self::FrontRightOfCenter,
        Self::BackCenter,
        Self::SideLeft,
        Self::SideRight,
    ];

    #[must_use]
    pub const fn rank(self) -> u32 {
        match self {
            Self::FrontLeft => 0,
            Self::FrontRight => 1,
            Self::FrontCenter => 2,
            Self::LowFrequency => 3,
            Self::BackLeft => 4,
            Self::BackRight => 5,
            Self::FrontLeftOfCenter => 6,
            Self::FrontRightOfCenter => 7,
            Self::BackCenter => 8,
            Self::SideLeft => 9,
            Self::SideRight => 10,
        }
    }

    const fn bit(self) -> u16 {
        1 << self.rank()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ChannelLayout(u16);

impl ChannelLayout {
    #[must_use]
    pub fn new(positions: impl IntoIterator<Item = ChannelPosition>) -> Self {
        Self(
            positions
                .into_iter()
                .fold(0, |bits, position| bits | position.bit()),
        )
    }

    #[must_use]
    pub fn positions(self) -> Vec<ChannelPosition> {
        ChannelPosition::ALL
            .into_iter()
            .filter(|position| self.0 & position.bit() != 0)
            .collect()
    }

    #[must_use]
    pub const fn count(self) -> u32 {
        self.0.count_ones()
    }
}
