// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use super::{ForwardAxisFit, ReadingInterval};
use crate::device_sample::GRAVITY;
use crate::navigation_filter::SampleMean;
use crate::vector::Vector3;

const GRADE_DEGREES: f64 = 6.0;
const SPEED: f64 = 15.0;
const ACCELERATIONS: [f64; 10] = [1.2, -0.8, 0.4, -1.5, 0.9, 0.0, -0.3, 1.6, -1.1, 0.6];
const TURN_RATES: [f64; 10] = [0.0, 0.05, -0.04, 0.02, 0.0, -0.06, 0.03, 0.0, 0.04, -0.02];

struct Road {
    up: Vector3,
    left: Vector3,
    forward: Vector3,
    bias: Vector3,
}

impl Road {
    fn new() -> Self {
        let up = Vector3::new(0.2, -0.3, 0.9).direction();
        let level = Vector3::new(1.0, 0.4, 0.0).across(up).direction();
        let grade = GRADE_DEGREES.to_radians();
        Self {
            up,
            left: up.cross(level).direction(),
            forward: level * grade.cos() + up * grade.sin(),
            bias: Vector3::new(0.05, -0.02, 0.03),
        }
    }

    fn interval(&self, acceleration: f64, turn_rate: f64) -> ReadingInterval {
        ReadingInterval {
            duration: 1.0,
            acceleration,
            mean_speed: SPEED,
            mean: SampleMean {
                force: self.up * GRAVITY
                    + self.forward * acceleration
                    + self.left * (SPEED * turn_rate)
                    + self.bias,
                rate: self.up * turn_rate,
                up: Some(self.up),
            },
        }
    }
}

#[test]
fn the_fit_returns_the_axis_along_the_road_on_a_grade() {
    let road = Road::new();
    let mut fit = ForwardAxisFit::default();
    let axis = (ACCELERATIONS.iter().zip(TURN_RATES))
        .map(|(acceleration, turn)| fit.add(road.interval(*acceleration, turn)))
        .last()
        .flatten();

    assert!(
        axis.is_some_and(|axis| (axis - road.forward).length() < 1e-2),
        "{axis:?} against {:?}",
        road.forward
    );
}

#[test]
fn the_fit_returns_no_axis_before_the_accelerations_spread() {
    let road = Road::new();

    assert_eq!(
        ForwardAxisFit::default().add(road.interval(ACCELERATIONS[0], TURN_RATES[0])),
        None
    );
}
