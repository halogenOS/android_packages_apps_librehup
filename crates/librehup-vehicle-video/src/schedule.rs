// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::num::NonZeroU32;
use std::time::Duration;

const NANOSECONDS_PER_SECOND: u64 = 1_000_000_000;

pub struct FrameSchedule {
    interval_nanoseconds: u64,
    next: u64,
}

impl FrameSchedule {
    /// # Errors
    /// Returns an error when the timeline has run out of frames.
    pub fn new(
        frames_per_second: NonZeroU32,
        elapsed: Duration,
    ) -> Result<Self, TimelineExhausted> {
        let interval_nanoseconds = NANOSECONDS_PER_SECOND / u64::from(frames_per_second.get());
        let passed = slots_before(elapsed, interval_nanoseconds)?;
        Ok(Self {
            interval_nanoseconds,
            next: passed.checked_add(1).ok_or(TimelineExhausted)?,
        })
    }

    #[must_use]
    pub const fn interval(&self) -> Duration {
        Duration::from_nanos(self.interval_nanoseconds)
    }

    /// # Errors
    /// Returns an error when the timeline has run out of frames.
    pub fn next_timestamp(&self) -> Result<Duration, TimelineExhausted> {
        self.timestamp(self.next)
    }

    /// # Errors
    /// Returns an error when the timeline has run out of frames.
    pub fn begin_frame(&mut self, elapsed: Duration) -> Result<Duration, TimelineExhausted> {
        let reached = slots_before(elapsed, self.interval_nanoseconds)?;
        let number = self.next.max(reached);
        self.next = number.checked_add(1).ok_or(TimelineExhausted)?;
        self.timestamp(number)
    }

    fn timestamp(&self, number: u64) -> Result<Duration, TimelineExhausted> {
        number
            .checked_mul(self.interval_nanoseconds)
            .map(Duration::from_nanos)
            .ok_or(TimelineExhausted)
    }
}

fn slots_before(elapsed: Duration, interval_nanoseconds: u64) -> Result<u64, TimelineExhausted> {
    let slots = elapsed.as_nanos() / u128::from(interval_nanoseconds);
    u64::try_from(slots).map_err(|_| TimelineExhausted)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TimelineExhausted;

impl Display for TimelineExhausted {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("the timeline of the vehicle video has run out of frames")
    }
}

impl StdError for TimelineExhausted {}
