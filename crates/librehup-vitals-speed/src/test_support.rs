// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::time::{Duration, Instant};

use crate::time::Moment;

pub(crate) fn moment(seconds: f64) -> Moment {
    let origin = Instant::now();
    let offset = Duration::from_secs_f64(seconds.abs());
    if seconds < 0.0 {
        Moment::of(origin, origin + offset)
    } else {
        Moment::of(origin + offset, origin)
    }
}

pub(crate) struct Random(u64);

impl Random {
    pub(crate) const fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        mixed ^ (mixed >> 31)
    }

    pub(crate) fn uniform(&mut self) -> f64 {
        let mantissa = u32::try_from(self.next() >> 43).unwrap_or(0);
        f64::from(mantissa) / f64::from(1_u32 << 21)
    }

    pub(crate) fn normal(&mut self) -> f64 {
        (0..12).map(|_| self.uniform()).sum::<f64>() - 6.0
    }
}
