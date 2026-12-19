// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use crate::settle::Settled;
use crate::time_constant::share_kept_per_frame;

#[cfg(test)]
mod tests;

const THRESHOLD_DB: f64 = -30.0;
const RATIO: f64 = 6.0;
const KNEE_DB: f64 = 6.0;
const ATTACK: Duration = Duration::from_millis(10);
const RELEASE: Duration = Duration::from_millis(250);

#[derive(Debug)]
pub(crate) struct Compressor {
    reduction_db: f64,
    attack: f64,
    release: f64,
    settled: Settled,
}

impl Compressor {
    pub(crate) fn new(sample_rate: u32, settled: Settled) -> Self {
        Self {
            reduction_db: 0.0,
            attack: share_kept_per_frame(ATTACK, sample_rate),
            release: share_kept_per_frame(RELEASE, sample_rate),
            settled,
        }
    }

    pub(crate) fn at_rest(&self) -> bool {
        self.reduction_db == 0.0
    }

    pub(crate) const fn rest(&mut self) {
        self.reduction_db = 0.0;
    }

    pub(crate) fn gain(&mut self, detector: f64) -> f64 {
        let level = 20.0 * detector.max(f64::MIN_POSITIVE).log10();
        let over = level - THRESHOLD_DB;
        let half_knee = KNEE_DB / 2.0;
        let slope = 1.0 - RATIO.recip();
        let target = if over <= -half_knee {
            0.0
        } else if over >= half_knee {
            slope * over
        } else {
            slope * (over + half_knee).powi(2) / (2.0 * KNEE_DB)
        };
        let coefficient = if target > self.reduction_db {
            self.attack
        } else {
            self.release
        };
        self.reduction_db = coefficient * self.reduction_db + (1.0 - coefficient) * target;
        let gain = 10.0_f64.powf(-self.reduction_db / 20.0);
        if self.settled.settles(gain) {
            self.reduction_db = 0.0;
            1.0
        } else {
            gain
        }
    }
}
