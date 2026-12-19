// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::VecDeque;

const OUTSIDE_SPREADS: f64 = 3.0;
const JUDGED_READINGS: usize = 5;
const OUTSIDE_READINGS: usize = 3;

#[derive(Debug, Default)]
pub(crate) struct MissedReadings {
    outside: VecDeque<bool>,
}

impl MissedReadings {
    pub(crate) fn starts_again_after(&mut self, likelihood: f64) -> bool {
        let outside_likelihood = (-OUTSIDE_SPREADS * OUTSIDE_SPREADS / 2.0).exp();
        self.outside.push_front(likelihood < outside_likelihood);
        self.outside.truncate(JUDGED_READINGS);
        if self.outside.iter().filter(|outside| **outside).count() < OUTSIDE_READINGS {
            return false;
        }
        self.outside.clear();
        true
    }
}

#[cfg(test)]
mod tests;
