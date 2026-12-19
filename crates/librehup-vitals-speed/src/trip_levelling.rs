// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use crate::acceleration_regression::{AccelerationRegression, IntervalAccelerations, is_found};
use crate::device_sample::GRAVITY;
use crate::filter_state::VehicleAxes;
use crate::forward_axis_fit::ReadingInterval;

const GRAVITY_TOLERANCE: f64 = 0.25;

#[derive(Debug, Default)]
pub(crate) struct TripLevelling {
    regression: AccelerationRegression,
}

impl TripLevelling {
    pub(crate) fn add(&mut self, interval: ReadingInterval) -> Option<VehicleAxes> {
        let up_guess = self
            .regression
            .mean()
            .unwrap_or(interval.mean.force)
            .direction();
        let fit = self.regression.add(IntervalAccelerations {
            duration: interval.duration,
            forward: interval.acceleration,
            centripetal: interval.mean_speed * interval.mean.rate.dot(up_guess),
            mean: interval.mean.force,
        })?;
        let up = fit.x.direction();
        let ahead = fit.y.across(up);
        if (fit.x.length() - GRAVITY).abs() > GRAVITY_TOLERANCE || !is_found(ahead) {
            return None;
        }
        Some(VehicleAxes {
            up,
            ahead: ahead.direction(),
        })
    }
}
