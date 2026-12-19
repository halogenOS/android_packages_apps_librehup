// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::ops::{Add, Sub};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub(crate) struct Moment(f64);

impl Moment {
    pub(crate) fn of(at: Instant, origin: Instant) -> Self {
        match at.checked_duration_since(origin) {
            Some(after) => Self(after.as_secs_f64()),
            None => Self(-origin.duration_since(at).as_secs_f64()),
        }
    }

    pub(crate) fn instant(self, origin: Instant) -> Option<Instant> {
        let offset = Duration::try_from_secs_f64(self.0.abs()).ok()?;
        if self.0 < 0.0 {
            origin.checked_sub(offset)
        } else {
            origin.checked_add(offset)
        }
    }

    pub(crate) const fn seconds(self) -> f64 {
        self.0
    }
}

impl Sub for Moment {
    type Output = f64;

    fn sub(self, earlier: Self) -> f64 {
        self.0 - earlier.0
    }
}

impl Add<f64> for Moment {
    type Output = Self;

    fn add(self, seconds: f64) -> Self {
        Self(self.0 + seconds)
    }
}

impl Sub<f64> for Moment {
    type Output = Self;

    fn sub(self, seconds: f64) -> Self {
        Self(self.0 - seconds)
    }
}

impl Add<Duration> for Moment {
    type Output = Self;

    fn add(self, span: Duration) -> Self {
        self + span.as_secs_f64()
    }
}

impl Sub<Duration> for Moment {
    type Output = Self;

    fn sub(self, span: Duration) -> Self {
        self - span.as_secs_f64()
    }
}
