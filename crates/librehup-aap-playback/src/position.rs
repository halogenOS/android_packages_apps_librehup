// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use librehup_media_core::Progress;

use crate::ClockReading;

const NANOS_PER_SECOND: u128 = Duration::from_secs(1).as_nanos();

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Position {
    at: Duration,
    start: Duration,
    end: Duration,
    per_second: Option<Duration>,
}

impl Position {
    pub(crate) fn of(progress: &Progress, moving: bool, read_at: ClockReading) -> Self {
        let taken = Self {
            at: progress.taken_at(),
            start: progress.position(),
            end: progress.duration(),
            per_second: moving
                .then(|| Duration::try_from_secs_f32(progress.speed()).ok())
                .flatten()
                .filter(|per_second| !per_second.is_zero()),
        };
        Self {
            at: read_at.session,
            start: taken.at(read_at.device),
            ..taken
        }
    }

    pub(crate) fn at(&self, now: Duration) -> Duration {
        let moved = self.per_second.map_or(Some(0), |per_second| {
            let elapsed = now.saturating_sub(self.at).as_nanos();
            Some(elapsed.checked_mul(per_second.as_nanos())? / NANOS_PER_SECOND)
        });
        let end = self.end.as_nanos();
        let reached = moved
            .and_then(|moved| self.start.as_nanos().checked_add(moved))
            .map_or(end, |reached| reached.min(end));
        Duration::from_nanos_u128(reached)
    }

    pub(crate) fn reaching(&self, target: Duration) -> Option<Duration> {
        let distance = target
            .checked_sub(self.start)
            .filter(|_| target <= self.end)?;
        let time = (distance.as_nanos() * NANOS_PER_SECOND).div_ceil(self.per_second?.as_nanos());
        let reached = self.at.as_nanos().checked_add(time)?;
        (reached <= Duration::MAX.as_nanos()).then(|| Duration::from_nanos_u128(reached))
    }
}
