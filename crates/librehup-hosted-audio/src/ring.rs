// SPDX-License-Identifier: GPL-3.0-only
use std::num::NonZeroU64;
use std::time::Duration;

pub use librehup_audio_ring::{Malformed, OutsideRing, Position};

use crate::Gain;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Count(i64);

impl Count {
    pub const ZERO: Self = Self(0);

    #[must_use]
    pub const fn get(self) -> u64 {
        self.0.unsigned_abs()
    }

    #[must_use]
    pub const fn stored(self) -> i64 {
        self.0
    }

    pub(crate) const fn next(self) -> Self {
        Self(self.0.saturating_add(1))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StreamEnd {
    Gone,
    Replaced,
    Invalid,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Played {
    pub generation: Count,
    pub position: Position,
    pub time: Duration,
    pub advancing: bool,
    pub underruns: Count,
}

pub trait StreamRing {
    fn capacity(&self) -> NonZeroU64;

    /// # Errors
    /// Returns an error for a position outside the contract.
    fn write_position(&mut self) -> Result<Position, Malformed>;

    /// # Errors
    /// Returns an error for a position outside the contract.
    fn moved_at(&self) -> Result<Option<Position>, Malformed>;

    /// # Errors
    /// Returns an error when the bytes pass the end of the ring.
    fn copy(&self, offset: u64, count: u64, into: &mut Vec<u8>) -> Result<(), OutsideRing>;

    fn publish_read(&mut self, position: Position);

    fn publish_played(&mut self, played: &Played);

    fn end(&mut self, end: StreamEnd);

    /// # Errors
    /// Returns an error for a gain outside the contract.
    fn gain(&self) -> Result<Gain, Malformed> {
        Ok(Gain::UNITY)
    }
}
