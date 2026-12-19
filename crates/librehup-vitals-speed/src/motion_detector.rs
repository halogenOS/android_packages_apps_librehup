// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::f64::consts::SQRT_2;
use std::time::Duration;

use crate::MOTION_SAMPLING_PERIOD;
use crate::device_sample::DeviceSample;
use crate::low_pass::approached;
use crate::quaternion::Quaternion;
use crate::running_mean::RunningMean;
use crate::time::Moment;
use crate::vector::Vector3;
use crate::window::{Before, Timed, TimedWindow};

const SHORT_SPAN: Duration = Duration::from_millis(150);
const LONG_SPAN: Duration = Duration::from_secs(1);
const RATE_HISTORY: Duration = Duration::from_millis(1500);
const TURN_SMOOTHING: Duration = Duration::from_millis(300);
const STILL_BEFORE: Duration = Duration::from_millis(500);
const STILL_AFTER: Duration = Duration::from_millis(300);
const STANDING_PERIOD: Duration = Duration::from_millis(200);
const CALM_SPAN: Duration = Duration::from_secs(1);
const AXES: f64 = 3.0;
const LIMIT_PER_SHAKING: f64 = 2.0 * SQRT_2;
const RATE_LIMIT_FLOOR: f64 = 0.02;
const FORCE_LIMIT_FLOOR: f64 = 0.08;
const FORCE_SHAKING_START: f64 = 8e-4;
const RATE_SHAKING_START: f64 = 5e-5;
const SHAKING_JUMP: f64 = 25.0;
const QUIET_SMOOTHING: Duration = Duration::from_secs(2);
const LOUD_SMOOTHING: Duration = Duration::from_secs(60);
const INDEPENDENT_SHARE: f64 = 0.3;
const RATE_VARIANCE_FLOOR: f64 = 1e-6;
const TILT_PERIOD: u32 = 5;
const TURN_AGAINST_TRAVEL_SPEED: f64 = 3.0;
const STANDING_TURN_SPEED: f64 = 0.3;
const STANDING_SPEED: f64 = 0.4;
const TILT_SPAN: Duration = Duration::from_secs(1);
const HAND_TILT_DEGREES: f64 = 15.0;
const HAND_TURN: f64 = 0.5;
const HAND_TIP: f64 = 1.0;
const TIP_PER_LIMIT: f64 = 4.0;
const MOVE_START_RATE_FLOOR: f64 = 0.15;
const MOVE_START_PER_LIMIT: f64 = 2.0;
const CALM_TILT_SPAN: Duration = Duration::from_millis(500);
const CALM_TILT_DEGREES: f64 = 2.0;
const CALM_TURN: f64 = 0.15;
const CALM_RATE_FLOOR: f64 = 0.1;

#[derive(Clone, Copy, Debug)]
pub(crate) struct SampleContext {
    pub gyroscope_bias: Vector3,
    pub up: Vector3,
    pub turn_rate: f64,
    pub turn_of_velocity: f64,
    pub turn_of_travel: f64,
    pub speed: f64,
    pub reading_zero: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum MotionEvent {
    HandMoveStarted { at: Moment, heading_turn: f64 },
    HandMoveEnded(Moment),
    Standing(Standing),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Standing {
    pub at: Moment,
    pub force: Vector3,
    pub gyroscope_rate: Option<Vector3>,
    pub rate_spread: f64,
}

#[derive(Clone, Copy, Debug)]
struct HandMove {
    heading_turn: f64,
    calm_since: Option<Moment>,
}

#[derive(Clone, Copy, Debug)]
struct Limits {
    rate: f64,
    force: f64,
}

#[derive(Debug)]
pub(crate) struct MotionDetector {
    short_force: RunningMean,
    short_rate: RunningMean,
    long_force: RunningMean,
    still_force: RunningMean,
    still_rate: RunningMean,
    attitudes: TimedWindow<Timed<Quaternion>>,
    rates: TimedWindow<Timed<f64>>,
    force_shaking: f64,
    rate_shaking: f64,
    attitude: Quaternion,
    tilt_over_span: f64,
    tilt_over_calm_span: f64,
    sample_count: u32,
    first_sample_at: Option<Moment>,
    loud_at: Option<Moment>,
    turning_at: Option<Moment>,
    standing_at: Option<Moment>,
    previous: Option<Moment>,
    hand_move: Option<HandMove>,
    turn_against_travel: f64,
    turn_beyond_shaking: f64,
}

impl Default for MotionDetector {
    fn default() -> Self {
        Self {
            short_force: RunningMean::new(SHORT_SPAN),
            short_rate: RunningMean::new(SHORT_SPAN),
            long_force: RunningMean::new(LONG_SPAN),
            still_force: RunningMean::new(STILL_AFTER.saturating_mul(2)),
            still_rate: RunningMean::new(STILL_AFTER.saturating_mul(2)),
            attitudes: TimedWindow::new(TILT_SPAN, Before::Dropped),
            rates: TimedWindow::new(RATE_HISTORY, Before::Dropped),
            force_shaking: FORCE_SHAKING_START,
            rate_shaking: RATE_SHAKING_START,
            attitude: Quaternion::IDENTITY,
            tilt_over_span: 0.0,
            tilt_over_calm_span: 0.0,
            sample_count: 0,
            first_sample_at: None,
            loud_at: None,
            turning_at: None,
            standing_at: None,
            previous: None,
            hand_move: None,
            turn_against_travel: 0.0,
            turn_beyond_shaking: 0.0,
        }
    }
}

impl MotionDetector {
    pub(crate) const fn turn_beyond_shaking(&self) -> f64 {
        self.turn_beyond_shaking
    }

    pub(crate) fn hand_turn(&self) -> Option<f64> {
        self.hand_move.map(|hand_move| hand_move.heading_turn)
    }

    pub(crate) const fn hand_moving(&self) -> bool {
        self.hand_move.is_some()
    }

    pub(crate) fn add(
        &mut self,
        sample: &DeviceSample,
        context: &SampleContext,
    ) -> Vec<MotionEvent> {
        let at = sample.at;
        let step = self
            .previous
            .map_or(MOTION_SAMPLING_PERIOD.as_secs_f64(), |previous| {
                at - previous
            });
        self.previous = Some(at);
        let first_sample_at = *self.first_sample_at.get_or_insert(at);
        self.attitude = self
            .attitude
            .turned_by((sample.rate - context.gyroscope_bias) * step);
        let force = self.attitude.matrix() * sample.force;
        self.short_force.add(at, force);
        self.short_rate.add(at, sample.rate);
        self.long_force.add(at, force);
        self.still_force.add(at, sample.force);
        self.still_rate.add(at, sample.rate);
        let limits = Limits {
            rate: RATE_LIMIT_FLOOR.max(LIMIT_PER_SHAKING * self.rate_shaking.sqrt()),
            force: FORCE_LIMIT_FLOOR.max(LIMIT_PER_SHAKING * self.force_shaking.sqrt()),
        };
        let rate = (self.short_rate.mean() - context.gyroscope_bias).length();
        let force_change = (self.short_force.mean() - self.long_force.mean()).length();
        if self.hand_move.is_none() {
            let quiet = rate < limits.rate && force_change < limits.force;
            self.measure_shaking(sample, force, quiet, step);
        }
        if force_change >= limits.force {
            self.loud_at = Some(at);
        }
        if rate >= limits.rate {
            self.turning_at = Some(at);
        }
        self.rates.add(Timed { at, value: rate }, drop);
        self.measure_tilt(at, context.up);
        self.follow_turn_against_travel(context, step);
        let hand = self.follow_hand(at, rate, limits, context);
        let standing = self.standing(at, first_sample_at, context);
        hand.into_iter()
            .chain(standing.map(MotionEvent::Standing))
            .collect()
    }

    fn measure_shaking(&mut self, sample: &DeviceSample, force: Vector3, quiet: bool, step: f64) {
        let time_constant = if quiet {
            QUIET_SMOOTHING
        } else {
            LOUD_SMOOTHING
        };
        let force_spread = ((force - self.short_force.mean()).squared_length() / AXES)
            .min(SHAKING_JUMP * self.force_shaking);
        let rate_spread = ((sample.rate - self.short_rate.mean()).squared_length() / AXES)
            .min(SHAKING_JUMP * self.rate_shaking);
        self.force_shaking = approached(self.force_shaking, force_spread, step, time_constant);
        self.rate_shaking = approached(self.rate_shaking, rate_spread, step, time_constant);
    }

    fn measure_tilt(&mut self, at: Moment, up: Vector3) {
        let now = self.attitude;
        self.attitudes.add(Timed { at, value: now }, drop);
        self.sample_count = self.sample_count.wrapping_add(1);
        if !self.sample_count.is_multiple_of(TILT_PERIOD) {
            return;
        }
        if let Some(oldest) = self.attitudes.first() {
            self.tilt_over_span = tilt_between(oldest.value, now, up);
        }
        let calm_from = at - CALM_TILT_SPAN;
        if let Some(calm) = (self.attitudes.iter()).find(|attitude| attitude.at >= calm_from) {
            self.tilt_over_calm_span = tilt_between(calm.value, now, up);
        }
    }

    fn follow_turn_against_travel(&mut self, context: &SampleContext, step: f64) {
        let travel_compared = context.speed > TURN_AGAINST_TRAVEL_SPEED;
        let turn_against = if travel_compared {
            context.turn_rate - context.turn_of_velocity
        } else if context.speed < STANDING_TURN_SPEED {
            context.turn_rate
        } else {
            0.0
        };
        self.turn_against_travel =
            approached(self.turn_against_travel, turn_against, step, TURN_SMOOTHING);
        let travel_shaking = if travel_compared {
            self.force_shaking / (context.speed * context.speed)
        } else {
            0.0
        };
        let variance =
            (self.rate_shaking + travel_shaking) * step / (2.0 * TURN_SMOOTHING.as_secs_f64());
        let noise = LIMIT_PER_SHAKING * variance.sqrt();
        self.turn_beyond_shaking = (self.turn_against_travel.abs() - noise).max(0.0);
    }

    fn follow_hand(
        &mut self,
        at: Moment,
        rate: f64,
        limits: Limits,
        context: &SampleContext,
    ) -> Option<MotionEvent> {
        let Some(current) = self.hand_move else {
            return self.start_hand_move(at, limits, context);
        };
        let calm = self.tilt_over_calm_span < CALM_TILT_DEGREES.to_radians()
            && self.turn_against_travel.abs() < CALM_TURN
            && rate < CALM_RATE_FLOOR.max(limits.rate);
        let calm_since = calm.then(|| current.calm_since.unwrap_or(at));
        if let Some(since) = calm_since.filter(|since| at - *since >= CALM_SPAN.as_secs_f64()) {
            self.hand_move = None;
            return Some(MotionEvent::HandMoveEnded(since));
        }
        self.hand_move = Some(HandMove {
            calm_since,
            ..current
        });
        None
    }

    fn start_hand_move(
        &mut self,
        at: Moment,
        limits: Limits,
        context: &SampleContext,
    ) -> Option<MotionEvent> {
        let tip = (self.short_rate.mean() - context.gyroscope_bias)
            .across(context.up)
            .length();
        let tipping = tip > HAND_TIP.max(TIP_PER_LIMIT * limits.rate);
        if self.tilt_over_span <= HAND_TILT_DEGREES.to_radians()
            && self.turn_against_travel.abs() <= HAND_TURN
            && !tipping
        {
            return None;
        }
        let start_rate = MOVE_START_RATE_FLOOR.max(MOVE_START_PER_LIMIT * limits.rate);
        let start = (self.rates.iter())
            .rev()
            .take_while(|rate| rate.value >= start_rate)
            .last()
            .map_or(at, |rate| rate.at);
        let heading_turn = if context.speed > TURN_AGAINST_TRAVEL_SPEED {
            context.turn_of_travel
        } else {
            0.0
        };
        self.hand_move = Some(HandMove {
            heading_turn,
            calm_since: None,
        });
        Some(MotionEvent::HandMoveStarted {
            at: start,
            heading_turn,
        })
    }

    fn standing(
        &mut self,
        at: Moment,
        first_sample_at: Moment,
        context: &SampleContext,
    ) -> Option<Standing> {
        let tested = at - STILL_AFTER;
        let from = tested - STILL_BEFORE;
        let quiet = first_sample_at <= from && self.loud_at.is_none_or(|loud| loud < from);
        let due = (self.standing_at)
            .is_none_or(|standing| at - standing >= STANDING_PERIOD.as_secs_f64());
        if !quiet
            || !due
            || context.speed >= STANDING_SPEED
            || !context.reading_zero
            || self.hand_move.is_some()
        {
            return None;
        }
        self.standing_at = Some(at);
        let gyroscope_still = self.turning_at.is_none_or(|turning| turning < from);
        let samples = crate::numbers::real(self.still_rate.count());
        let rate_variance =
            (self.rate_shaking / (samples * INDEPENDENT_SHARE)).max(RATE_VARIANCE_FLOOR);
        Some(Standing {
            at: tested,
            force: self.still_force.mean(),
            gyroscope_rate: gyroscope_still.then(|| self.still_rate.mean()),
            rate_spread: rate_variance.sqrt(),
        })
    }
}

fn tilt_between(then: Quaternion, now: Quaternion, up: Vector3) -> f64 {
    (then.inverse() * now).rotation_vector().across(up).length()
}

#[cfg(test)]
mod tests;
