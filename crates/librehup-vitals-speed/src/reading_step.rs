// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeSet;

use num_traits::ToPrimitive;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ReadingStep {
    WholeMilesPerHour,
    WholeKilometresPerHour,
    TenthMilesPerHour,
    TenthKilometresPerHour,
    CentimetresPerSecond,
    MillimetresPerSecond,
}

const SENT_PRECISION: f64 = 0.000_6;
const STEP_TOLERANCE: f64 = 0.01;
const MILE_PER_HOUR: f64 = 0.447_04;
const KILOMETRE_PER_HOUR: f64 = 1.0 / 3.6;

impl ReadingStep {
    const LARGEST_FIRST: [Self; 6] = [
        Self::WholeMilesPerHour,
        Self::WholeKilometresPerHour,
        Self::TenthMilesPerHour,
        Self::TenthKilometresPerHour,
        Self::CentimetresPerSecond,
        Self::MillimetresPerSecond,
    ];

    pub(crate) const fn size(self) -> f64 {
        match self {
            Self::WholeMilesPerHour => MILE_PER_HOUR,
            Self::WholeKilometresPerHour => KILOMETRE_PER_HOUR,
            Self::TenthMilesPerHour => MILE_PER_HOUR / 10.0,
            Self::TenthKilometresPerHour => KILOMETRE_PER_HOUR / 10.0,
            Self::CentimetresPerSecond => 0.01,
            Self::MillimetresPerSecond => 0.001,
        }
    }

    pub(crate) fn rounding_spread(self) -> f64 {
        self.size() / 12.0_f64.sqrt()
    }

    fn divides(self, value: f64) -> bool {
        let steps = value / self.size();
        (steps - steps.round()).abs() * self.size() <= SENT_PRECISION + STEP_TOLERANCE * self.size()
    }
}

const MICROS: f64 = 1e6;
const MINIMUM_VALUES: usize = 6;
const MAXIMUM_VALUES: usize = 400;

#[derive(Debug)]
pub(crate) struct ReadingStepLearner {
    values: BTreeSet<i64>,
    step: ReadingStep,
}

impl Default for ReadingStepLearner {
    fn default() -> Self {
        Self {
            values: BTreeSet::new(),
            step: ReadingStep::WholeKilometresPerHour,
        }
    }
}

impl ReadingStepLearner {
    pub(crate) const fn step(&self) -> ReadingStep {
        self.step
    }

    pub(crate) fn add(&mut self, speed: f64) {
        if speed <= 0.0 || self.values.len() > MAXIMUM_VALUES {
            return;
        }
        let Some(micros) = (speed * MICROS).round().to_i64() else {
            return;
        };
        if !self.values.insert(micros) || self.values.len() < MINIMUM_VALUES {
            return;
        }
        let values = &self.values;
        if let Some(step) = ReadingStep::LARGEST_FIRST.into_iter().find(|step| {
            values
                .iter()
                .all(|&value| step.divides(value.to_f64().unwrap_or(f64::NAN) / MICROS))
        }) {
            self.step = step;
        }
    }
}

#[cfg(test)]
mod tests;
