// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};

use num_traits::ToPrimitive;

#[cfg(test)]
mod tests;

const UNIT_BITS: u32 = 24;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Gain {
    left: u32,
    right: u32,
}

impl Gain {
    pub const UNIT: u32 = 1 << UNIT_BITS;

    pub const UNITY: Self = Self {
        left: Self::UNIT,
        right: Self::UNIT,
    };

    /// # Errors
    /// Returns an error for a gain that is not a number from 0 to 1.
    pub fn new(left: f32, right: f32) -> Result<Self, GainOutOfRange> {
        Ok(Self {
            left: fixed(left)?,
            right: fixed(right)?,
        })
    }

    #[must_use]
    pub const fn of_channel(self, channel: u32, channels: u32) -> u32 {
        match (channels, channel) {
            (2.., 0) => self.left,
            (2.., 1) => self.right,
            _ => self.left.midpoint(self.right),
        }
    }

    #[must_use]
    pub fn factor_of_channel(self, channel: u32, channels: u32) -> f64 {
        f64::from(self.of_channel(channel, channels)) / f64::from(Self::UNIT)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GainOutOfRange;

impl Display for GainOutOfRange {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("a gain is not a number from 0 to 1")
    }
}

impl StdError for GainOutOfRange {}

fn fixed(gain: f32) -> Result<u32, GainOutOfRange> {
    (0.0..=1.0)
        .contains(&gain)
        .then(|| (f64::from(gain) * f64::from(Gain::UNIT)).round())
        .and_then(|parts| parts.to_u32())
        .ok_or(GainOutOfRange)
}
