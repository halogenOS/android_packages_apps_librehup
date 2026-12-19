// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::iter;
use std::time::{Duration, Instant};

const REMEASURE_AFTER: Duration = Duration::from_secs(10);
const OFFSET_READINGS: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ClockReading {
    pub before: Instant,
    pub boot: Duration,
    pub after: Instant,
}

impl ClockReading {
    fn gap(&self) -> Duration {
        self.after.saturating_duration_since(self.before)
    }

    fn instant_at(&self, boot: Duration) -> Option<Instant> {
        let middle = self.before.checked_add(self.gap() / 2)?;
        match boot.checked_sub(self.boot) {
            Some(later) => middle.checked_add(later),
            None => middle.checked_sub(self.boot.saturating_sub(boot)),
        }
    }
}

#[derive(Debug)]
pub(crate) struct SensorClock<R> {
    read: R,
    reading: ClockReading,
}

impl<R: FnMut() -> Option<ClockReading>> SensorClock<R> {
    pub(crate) fn new(mut read: R) -> Option<Self> {
        let reading = closest_reading(&mut read)?;
        Some(Self { read, reading })
    }

    pub(crate) fn instant_at(&mut self, timestamp: Duration) -> Option<Instant> {
        if timestamp.saturating_sub(self.reading.boot) >= REMEASURE_AFTER {
            self.reading = closest_reading(&mut self.read)?;
        }
        self.reading.instant_at(timestamp)
    }
}

fn closest_reading(read: &mut impl FnMut() -> Option<ClockReading>) -> Option<ClockReading> {
    let first = read()?;
    iter::repeat_with(read)
        .take(OFFSET_READINGS - 1)
        .try_fold(first, |closest, reading| {
            let reading = reading?;
            Some(if reading.gap() < closest.gap() {
                reading
            } else {
                closest
            })
        })
}

#[cfg(test)]
mod tests;
