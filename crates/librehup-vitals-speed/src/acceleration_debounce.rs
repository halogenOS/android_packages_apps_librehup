// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_vehicle_data::Acceleration;

use crate::time::Moment;

#[derive(Debug, Default)]
pub(crate) struct AccelerationDebounce {
    direction: f64,
    progress: f64,
    held: f64,
    last: Option<Moment>,
}

impl AccelerationDebounce {
    pub(crate) fn passed(&self) -> bool {
        self.progress >= 1.0
    }

    pub(crate) const fn held_back(&self) -> f64 {
        self.held
    }

    pub(crate) fn add(&mut self, at: Moment, acceleration: f64) {
        let step = self.last.map_or(0.0, |last| (at - last).max(0.0));
        self.last = Some(at);
        let direction = signum(acceleration);
        if direction.total_cmp(&self.direction).is_ne() {
            self.direction = direction;
            self.progress = 0.0;
        }
        let per_second = Acceleration::from_meters_per_second_squared(acceleration.abs())
            .map_or(f64::INFINITY, Acceleration::kilometers_per_hour_per_second);
        self.progress += step * per_second.exp2();
        self.held = if self.passed() {
            0.0
        } else {
            self.held + acceleration * step
        };
    }

    pub(crate) fn release(&mut self) {
        self.held = 0.0;
    }
}

fn signum(value: f64) -> f64 {
    if value == 0.0 { 0.0 } else { value.signum() }
}

#[cfg(test)]
mod tests;
