// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use crate::matrix3::Matrix3;
use crate::vector::Vector3;

const FORGETTING: Duration = Duration::from_secs(300);
const MINIMUM_SPREAD: f64 = 0.6;
const RIDGE: Vector3 = Vector3::new(1e-6, 1e-3, 1e-3);
const AXIS_SHORTEST: f64 = 0.8;
const AXIS_LONGEST: f64 = 1.25;

#[derive(Clone, Copy, Debug)]
pub(crate) struct IntervalAccelerations {
    pub duration: f64,
    pub forward: f64,
    pub centripetal: f64,
    pub mean: Vector3,
}

#[derive(Debug)]
pub(crate) struct AccelerationRegression {
    moments: Matrix3,
    products: Matrix3,
}

impl Default for AccelerationRegression {
    fn default() -> Self {
        Self {
            moments: Matrix3::ZERO,
            products: Matrix3::ZERO,
        }
    }
}

impl AccelerationRegression {
    pub(crate) fn mean(&self) -> Option<Vector3> {
        (self.moments.x.x > 0.0).then(|| self.products.x / self.moments.x.x)
    }

    pub(crate) fn add(&mut self, interval: IntervalAccelerations) -> Option<Matrix3> {
        let seconds = interval.duration;
        let regressors = Vector3::new(1.0, interval.forward, interval.centripetal);
        let forgetting = (-seconds / FORGETTING.as_secs_f64()).exp();
        self.moments = self.moments * forgetting + Matrix3::outer(regressors, regressors) * seconds;
        self.products =
            self.products * forgetting + Matrix3::outer(regressors, interval.mean) * seconds;
        let spread = self.moments.y.y - self.moments.x.y * self.moments.x.y / self.moments.x.x;
        if spread < MINIMUM_SPREAD {
            return None;
        }
        Some((self.moments + Matrix3::diagonal(RIDGE)).inverse()? * self.products)
    }
}

pub(crate) fn is_found(axis: Vector3) -> bool {
    let length = axis.length();
    length > AXIS_SHORTEST && length < AXIS_LONGEST
}
