// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::f64::consts::PI;
use std::ops::RangeInclusive;

use crate::device_sample::GRAVITY;
use crate::error_state::{Block, Covariance, STATE_SIZE};
use crate::filter_state::{FilterState, HEADING_SPEED, LEVER_ARM_PRIOR, LEVER_ARM_SPREAD};
use crate::gear_log::Travel;
use crate::matrix::Matrix;
use crate::reading_step::ReadingStep;
use crate::time::Moment;
use crate::vector::Vector3;

pub(crate) const LARGEST_ACCELERATION: f64 = GRAVITY;
pub(crate) const READING_MODEL_SPREAD: f64 = 0.03;
const LEAD_SPREAD: f64 = 0.3;
pub(crate) const FIX_SPREAD: f64 = 0.12;
const STANDSTILL_SPREAD: f64 = 0.02;
const MINIMUM_FORWARD: f64 = 0.1;
const TILT_GROWTH: f64 = 0.03;
const VELOCITY_GROWTH: f64 = 0.3;

#[derive(Clone, Debug)]
pub(crate) struct Applied {
    pub state: FilterState,
    pub likelihood: Option<f64>,
    pub shows_motion_at_rest: bool,
}

impl Applied {
    const fn of(state: FilterState) -> Self {
        Self {
            state,
            likelihood: None,
            shows_motion_at_rest: false,
        }
    }

    pub(crate) const fn reading(state: FilterState, likelihood: f64) -> Self {
        Self {
            likelihood: Some(likelihood),
            ..Self::of(state)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Reading {
    pub at: Moment,
    pub speed: f64,
    pub step: ReadingStep,
    pub time_spread: f64,
}

impl Reading {
    pub(crate) fn range(&self) -> RangeInclusive<f64> {
        let half = self.step.size() / 2.0;
        self.speed - half..=self.speed + half
    }

    pub(crate) fn shows_standstill(&self) -> bool {
        self.range().contains(&0.0)
    }

    pub(crate) fn widest_spread(&self) -> f64 {
        self.spread_at(LARGEST_ACCELERATION)
    }

    fn lowest_speed(&self) -> f64 {
        self.range().start() - self.widest_spread()
    }

    fn spread_at(&self, acceleration: f64) -> f64 {
        READING_MODEL_SPREAD.hypot(acceleration * self.time_spread)
    }

    pub(crate) fn outruns(&self, standstill: Moment) -> bool {
        standstill > self.at
            && self.lowest_speed() > LARGEST_ACCELERATION * (standstill - self.at) + MINIMUM_FORWARD
    }

    fn applied_to(&self, state: &FilterState) -> Applied {
        let model = state.reading_model();
        if model.forward.abs() < MINIMUM_FORWARD {
            return Applied {
                shows_motion_at_rest: self.lowest_speed() > MINIMUM_FORWARD,
                ..Applied::of(state.clone())
            };
        }
        let mut sensitivity = model.sensitivity * state.road_factor();
        sensitivity[(0, Block::Offset.index())] = -1.0;
        let change = state.shown_acceleration();
        let predicted = state.shown_speed() - state.offset + change * (self.at - state.at);
        let noise = self.spread_at(change).hypot(LEAD_SPREAD);
        let update = state.updated_within(&sensitivity, predicted, &self.range(), noise * noise);
        Applied {
            state: FilterState {
                calibrations: state.calibrations + 1,
                ..update.state
            },
            ..update
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Fix {
    pub at: Moment,
    pub speed: f64,
    pub time_spread: f64,
}

impl Fix {
    fn applied_to(&self, state: &FilterState) -> Applied {
        let model = state.reading_model();
        let size = model.forward.abs();
        if size < MINIMUM_FORWARD {
            return Applied::of(state.clone());
        }
        let ratio = state.fix_scale();
        let mut sensitivity = model.sensitivity * state.speedometer_scale.recip();
        sensitivity[(0, Block::SpeedometerScale.index())] = -ratio * size / state.speedometer_scale;
        let change = ratio * state.acceleration;
        let predicted = ratio * size + change * (self.at - state.at);
        let spread = FIX_SPREAD.hypot(change * self.time_spread);
        let innovation = Matrix::column([self.speed - predicted]);
        Applied::of(state.updated(
            &sensitivity,
            &innovation,
            &Matrix::diagonal([spread * spread]),
        ))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Standstill {
    pub at: Moment,
    pub gyroscope_rate: Option<Vector3>,
    pub rate_spread: f64,
}

impl Standstill {
    fn applied_to(&self, state: &FilterState) -> Applied {
        let still = STANDSTILL_SPREAD * STANDSTILL_SPREAD;
        let (along_x, along_y) = (Block::Velocity.at(0), Block::Velocity.at(1));
        let velocity = state.velocity;
        let updated = match self.gyroscope_rate {
            None => {
                let mut sensitivity = Matrix::<2, STATE_SIZE>::ZERO;
                sensitivity[(0, along_x)] = 1.0;
                sensitivity[(1, along_y)] = 1.0;
                state.updated(
                    &sensitivity,
                    &Matrix::column([-velocity.x, -velocity.y]),
                    &Matrix::diagonal([still, still]),
                )
            }
            Some(rate) => {
                let mut sensitivity = Matrix::<5, STATE_SIZE>::ZERO;
                sensitivity[(0, along_x)] = 1.0;
                sensitivity[(1, along_y)] = 1.0;
                for axis in 0..3 {
                    sensitivity[(2 + axis, Block::GyroscopeBias.at(axis))] = 1.0;
                }
                let bias = rate - state.gyroscope_bias;
                let rate_variance = self.rate_spread * self.rate_spread;
                state.updated(
                    &sensitivity,
                    &Matrix::column([-velocity.x, -velocity.y, bias.x, bias.y, bias.z]),
                    &Matrix::diagonal([still, still, rate_variance, rate_variance, rate_variance]),
                )
            }
        };
        Applied::of(FilterState {
            calibrations: state.calibrations + 1,
            ..updated
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Measurement {
    Reading(Reading),
    Fix(Fix),
    Standstill(Standstill),
    Reacquisition { at: Moment, travel: Option<Travel> },
    ForwardAxis { at: Moment, axis: Vector3 },
    Flip(Moment),
}

impl Measurement {
    pub(crate) const fn at(&self) -> Moment {
        match self {
            Self::Reading(Reading { at, .. })
            | Self::Fix(Fix { at, .. })
            | Self::Standstill(Standstill { at, .. })
            | Self::Reacquisition { at, .. }
            | Self::ForwardAxis { at, .. }
            | Self::Flip(at) => *at,
        }
    }

    pub(crate) const fn ignored_while_hand_moves(&self) -> bool {
        match self {
            Self::Reading(_) | Self::Fix(_) | Self::ForwardAxis { .. } => true,
            Self::Standstill(_) | Self::Reacquisition { .. } | Self::Flip(_) => false,
        }
    }

    pub(crate) fn applied_to(&self, state: &FilterState) -> Applied {
        match self {
            Self::Reading(reading) => reading.applied_to(state),
            Self::Fix(fix) => fix.applied_to(state),
            Self::Standstill(standstill) => standstill.applied_to(state),
            Self::Reacquisition { travel, .. } => Applied::of(reacquired(state, *travel)),
            Self::ForwardAxis { axis, .. } => Applied::of(FilterState {
                forward_axis: Some(*axis),
                ..state.clone()
            }),
            Self::Flip(_) => Applied::of(flipped(state)),
        }
    }
}

fn reacquired(state: &FilterState, travel: Option<Travel>) -> FilterState {
    let mut covariance = state.covariance;
    for axis in 0..2 {
        covariance[(Block::Attitude.at(axis), Block::Attitude.at(axis))] +=
            TILT_GROWTH * TILT_GROWTH;
        covariance[(Block::Velocity.at(axis), Block::Velocity.at(axis))] +=
            VELOCITY_GROWTH * VELOCITY_GROWTH;
    }
    for (axis, spread) in LEVER_ARM_SPREAD.axes().into_iter().enumerate() {
        let index = Block::LeverArm.at(axis);
        covariance.clear(index);
        covariance[(index, index)] = spread * spread;
    }
    let reset = FilterState {
        lever_arm: LEVER_ARM_PRIOR,
        covariance,
        calibrations: 0,
        forward_axis: None,
        ..state.clone()
    };
    if reset.horizontal_speed() > HEADING_SPEED {
        reset.headed_along_travel(travel)
    } else {
        reset.without_heading()
    }
}

fn flipped(state: &FilterState) -> FilterState {
    let mirrored = |index: usize| {
        if index == Block::LeverArm.at(0) || index == Block::LeverArm.at(1) {
            -1.0
        } else {
            1.0
        }
    };
    let arm = state.lever_arm;
    FilterState {
        heading: (state.heading).map(|heading| heading + PI),
        lever_arm: Vector3::new(-arm.x, -arm.y, arm.z),
        covariance: Covariance::from_fn(|row, column| {
            state.covariance[(row, column)] * mirrored(row) * mirrored(column)
        }),
        ..state.clone()
    }
}

#[cfg(test)]
mod tests;
