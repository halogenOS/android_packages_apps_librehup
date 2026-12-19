// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use crate::acceleration_regression::{AccelerationRegression, IntervalAccelerations, is_found};
use crate::device_sample::GRAVITY;
use crate::navigation_filter::SampleMean;
use crate::vector::Vector3;

#[derive(Clone, Copy, Debug)]
pub(crate) struct ReadingInterval {
    pub duration: f64,
    pub acceleration: f64,
    pub mean_speed: f64,
    pub mean: SampleMean,
}

#[derive(Debug, Default)]
pub(crate) struct ForwardAxisFit {
    regression: AccelerationRegression,
}

impl ForwardAxisFit {
    pub(crate) fn add(&mut self, interval: ReadingInterval) -> Option<Vector3> {
        let up = interval.mean.up?;
        let fit = self.regression.add(IntervalAccelerations {
            duration: interval.duration,
            forward: interval.acceleration,
            centripetal: interval.mean_speed * interval.mean.rate.dot(up),
            mean: interval.mean.force - up * GRAVITY,
        })?;
        is_found(fit.y).then(|| fit.y.direction())
    }
}

#[cfg(test)]
mod tests;
