// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::time::{Duration, Instant};

use librehup_vehicle_data::{
    Acceleration, Arrival, Gear, SensorValues, SpeedTrack, VehicleMessage,
};

use crate::delay_fit::{DelayFit, DelayPrior};
use crate::device_motion::DeviceMotion;
use crate::device_sample::{DeviceSample, DeviceSamplePairing};
use crate::device_tracking::DeviceTracking;
use crate::filter_state::FilterState;
use crate::followed::{FilterRun, Followed, SensorSwitch};
use crate::forward_axis_fit::{ForwardAxisFit, ReadingInterval};
use crate::gear_log::{GearLog, Travel};
use crate::measurement::{
    Applied, FIX_SPREAD, Fix, Measurement, READING_MODEL_SPREAD, Reading, Standstill,
};
use crate::motion_detector::{MotionEvent, SampleContext, Standing};
use crate::navigation_filter::SampleTurns;
use crate::reading_cadence::{ReadingCadence, VehicleValue};
use crate::reading_predictor::ReadingPredictor;
use crate::reading_step::{ReadingStep, ReadingStepLearner};
use crate::send_clock::{SendClock, SendTime};
use crate::time::Moment;
use crate::track::Track;
use crate::track_blend::TrackBlend;
use crate::vector::Vector3;
use crate::window::Timed;

pub(crate) const READING_DELAY: DelayPrior = DelayPrior {
    longest: Duration::from_millis(2500),
    delay: Duration::from_secs(1),
    spread: Duration::from_millis(400),
    floor_spread: READING_MODEL_SPREAD,
};
pub(crate) const FIX_DELAY: DelayPrior = DelayPrior {
    longest: Duration::from_millis(1500),
    delay: Duration::from_millis(500),
    spread: Duration::from_millis(400),
    floor_spread: FIX_SPREAD,
};
const ZERO_READING: f64 = 0.05;
const HAND_MOVE_SETTLING: Duration = Duration::from_millis(2500);
const HOLD_MARGIN: Duration = Duration::from_secs(2);
const PREDICTOR_STANDSTILL_PERIOD: Duration = Duration::from_secs(1);
const LEVEL_INTERVAL: Duration = Duration::from_millis(300);
const LEVEL_HAND_MARGIN: Duration = Duration::from_millis(200);
const FIX_SPEED: f64 = 3.0;
const DISTRUSTED_KILOMETERS_PER_HOUR_PER_SECOND: f64 = 4.0;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ReadingUse {
    Stable,
    Unconfirmed,
    LeftOut,
}

#[derive(Debug)]
pub struct SpeedEstimator {
    origin: Instant,
    sends_speed: bool,
    gears: GearLog,
    pairing: DeviceSamplePairing,
    reading_clock: SendClock,
    cadence: ReadingCadence,
    fix_clock: SendClock,
    steps: ReadingStepLearner,
    reading_delay: DelayFit,
    fix_delay: DelayFit,
    predictor: ReadingPredictor,
    blend: TrackBlend,
    device: DeviceTracking,
    newest_update: Option<Timed<f64>>,
    previous_reading: Option<Timed<f64>>,
    hand_move_end: Option<Moment>,
    predictor_standstill: Option<Moment>,
}

impl SpeedEstimator {
    #[must_use]
    pub fn new(origin: Instant) -> Self {
        Self {
            origin,
            sends_speed: false,
            gears: GearLog::default(),
            pairing: DeviceSamplePairing::default(),
            reading_clock: SendClock::default(),
            cadence: ReadingCadence::default(),
            fix_clock: SendClock::default(),
            steps: ReadingStepLearner::default(),
            reading_delay: DelayFit::new(READING_DELAY),
            fix_delay: DelayFit::new(FIX_DELAY),
            predictor: ReadingPredictor::default(),
            blend: TrackBlend::default(),
            device: DeviceTracking::default(),
            newest_update: None,
            previous_reading: None,
            hand_move_end: None,
            predictor_standstill: None,
        }
    }

    pub fn follow(&mut self, arrival: &Arrival) -> Followed {
        let switch =
            SensorSwitch::asked_by(&arrival.message).filter(|switch| self.switch_sensors(*switch));
        if let VehicleMessage::Values(values) = &arrival.message {
            self.follow_values(self.moment(arrival.at), values);
        }
        Followed {
            switch,
            filter: self.checked_filter(),
        }
    }

    pub fn sense(&mut self, motion: DeviceMotion) -> FilterRun {
        match motion {
            DeviceMotion::SpecificForce { at, x, y, z } => {
                let force = Vector3::new(x, y, z);
                if force.is_finite() {
                    self.pairing.add_force(self.moment(at), force);
                }
            }
            DeviceMotion::TurnRate { at, x, y, z } => {
                let rate = Vector3::new(x, y, z);
                let at = self.moment(at);
                if let Some(sample) = rate
                    .is_finite()
                    .then(|| self.pairing.pair(at, rate))
                    .flatten()
                {
                    self.add_sample(sample);
                }
            }
        }
        self.checked_filter()
    }

    pub fn publish(&mut self, tick: Instant) -> Option<SpeedTrack> {
        let head = self.device.filter.head();
        let now = head.map_or_else(|| self.moment(tick), |head| head.at);
        self.predictor.commit(now);
        let predicted = self.predictor.estimate_at(now)?;
        let fallback = Track {
            speed: predicted.speed.max(0.0),
            acceleration: if predicted.speed > 0.0 {
                predicted.acceleration
            } else {
                predicted.acceleration.max(0.0)
            },
            ..predicted
        };
        let filtered = head
            .filter(|head| !self.device.detector.hand_moving() && head.calibrations >= 1)
            .map(|head| self.debounced(head));
        let hold_for = self.reading_delay.delay() + HOLD_MARGIN;
        self.blend
            .publish(now, filtered, fallback, hold_for)
            .speed_track(self.origin)
    }

    fn moment(&self, at: Instant) -> Moment {
        Moment::of(at, self.origin)
    }

    fn switch_sensors(&mut self, switch: SensorSwitch) -> bool {
        let sends = switch == SensorSwitch::On;
        if sends == self.sends_speed {
            return false;
        }
        self.sends_speed = sends;
        self.follow_device_again();
        true
    }

    fn checked_filter(&mut self) -> FilterRun {
        if self.device.filter.head().is_none_or(FilterState::is_finite) {
            return FilterRun::Continued;
        }
        self.follow_device_again();
        FilterRun::StartedAgain
    }

    fn follow_values(&mut self, at: Moment, values: &SensorValues) {
        match values {
            SensorValues::Speed { speed, .. } => {
                self.add_reading(at, speed.meters_per_second().abs());
            }
            SensorValues::Location {
                gps_speed: Some(speed),
                ..
            } => self.add_fix(at, speed.meters_per_second()),
            SensorValues::Gear(gear) => self.add_gear(at, *gear),
            SensorValues::NightMode(_)
            | SensorValues::Location {
                gps_speed: None, ..
            }
            | SensorValues::Fuel { .. }
            | SensorValues::ParkingBrake(_)
            | SensorValues::GpsSatellites { .. } => {}
        }
    }

    fn add_gear(&mut self, at: Moment, gear: Gear) {
        self.gears.add(at, gear);
    }

    fn debounced(&self, head: &FilterState) -> Track {
        let debounce = &self.device.debounce;
        Track {
            at: head.at,
            speed: (head.shown_speed() - debounce.held_back()).max(0.0),
            acceleration: if debounce.passed() {
                head.shown_acceleration()
            } else {
                0.0
            },
        }
    }

    fn follow_device_again(&mut self) {
        self.device = DeviceTracking::default();
        self.previous_reading = None;
        self.reading_delay.interrupt();
        self.fix_delay.interrupt();
    }

    fn add_sample(&mut self, sample: DeviceSample) {
        let step = self.device.step_to(sample.at);
        if let Some(head) = self.device.filter.head().cloned() {
            self.device.follow_travel(&head, step);
        }
        let context = self.context_of(&sample);
        let events = self.device.detector.add(&sample, &context);
        let turns = SampleTurns {
            hand: self.device.detector.hand_turn(),
            against_travel: self.device.detector.turn_beyond_shaking(),
        };
        let growth = self.device.filter.add_sample(sample, turns, &self.gears);
        for event in events {
            self.handle(event);
        }
        let Some(head) = self.device.filter.head().cloned() else {
            return;
        };
        if !self.device.detector.hand_moving() {
            self.device.record.add(sample.at, growth);
            self.device.debounce.add(head.at, head.shown_acceleration());
        }
        self.check_direction(&head, step);
    }

    fn context_of(&self, sample: &DeviceSample) -> SampleContext {
        let reading_zero = self
            .newest_update
            .is_some_and(|update| update.value < ZERO_READING);
        let turn_of_travel = self.device.turn_of_travel();
        let Some(head) = self.device.filter.head() else {
            let up = sample.force.direction();
            return SampleContext {
                gyroscope_bias: Vector3::ZERO,
                up,
                turn_rate: sample.rate.dot(up),
                turn_of_velocity: 0.0,
                turn_of_travel,
                speed: 0.0,
                reading_zero,
            };
        };
        SampleContext {
            gyroscope_bias: head.gyroscope_bias,
            up: head.attitude.z,
            turn_rate: (sample.rate - head.gyroscope_bias).dot(head.attitude.z),
            turn_of_velocity: head.turn_of_velocity().unwrap_or(0.0),
            turn_of_travel,
            speed: head.horizontal_speed(),
            reading_zero,
        }
    }

    fn handle(&mut self, event: MotionEvent) {
        match event {
            MotionEvent::HandMoveStarted { at, heading_turn } => {
                self.device
                    .filter
                    .mark_hand(at, Some(heading_turn), &self.gears);
                self.blend.hold(at);
                self.reading_delay.interrupt();
                self.fix_delay.interrupt();
            }
            MotionEvent::HandMoveEnded(at) => {
                self.device.filter.mark_hand(at, None, &self.gears);
                self.hand_move_end = Some(at);
                self.reacquire(at);
            }
            MotionEvent::Standing(standing) => self.stand(standing),
        }
    }

    fn stand(&mut self, standing: Standing) {
        self.device.standstill_at = Some(standing.at);
        let filter = &mut self.device.filter;
        if filter.head().is_none() {
            let bias = standing.gyroscope_rate.unwrap_or(Vector3::ZERO);
            let state = FilterState::at_rest(standing.at, standing.force, bias, self.steps.step());
            filter.start(&state, &self.gears);
        }
        if filter.head().is_some() {
            let standstill = Standstill {
                at: standing.at,
                gyroscope_rate: standing.gyroscope_rate,
                rate_spread: standing.rate_spread,
            };
            filter.add(Measurement::Standstill(standstill), &self.gears);
        }
        let due = (self.predictor_standstill)
            .is_none_or(|last| standing.at - last >= PREDICTOR_STANDSTILL_PERIOD.as_secs_f64());
        if due {
            self.predictor_standstill = Some(standing.at);
            self.predictor.add_standstill(standing.at);
        }
    }

    fn check_direction(&mut self, head: &FilterState, step: f64) {
        let travel = self.gears.travel_at(head.at);
        let device = &mut self.device;
        match travel.filter(|_| head.heading.is_some() && !device.detector.hand_moving()) {
            None => device.wrong_way.reset(),
            Some(travel) => {
                if device
                    .wrong_way
                    .turns_after(step, head.forward_speed(), travel)
                {
                    device.filter.add(Measurement::Flip(head.at), &self.gears);
                }
            }
        }
    }

    fn add_reading(&mut self, arrival: Moment, speed: f64) {
        let sent = self.reading_clock.sent_at(arrival);
        self.steps.add(speed);
        match self.cadence.add(sent, speed) {
            VehicleValue::Change(known_at) => self.add_update(sent, known_at, speed, false),
            VehicleValue::Repeat(known_at) => self.add_update(sent, known_at, speed, true),
            VehicleValue::Copy => {}
        }
    }

    fn add_update(&mut self, sent: SendTime, known_at: SendTime, speed: f64, repeat: bool) {
        let step = self.steps.step();
        let head = self.device.filter.head().cloned();
        let enters_fits = !repeat && !sent.is_off_clock();
        match &head {
            None => self.reading_delay.interrupt(),
            Some(head) if enters_fits && self.settled_at(sent.at) => {
                (self.reading_delay).add(
                    sent.at,
                    speed,
                    &self.device.record,
                    head.scale,
                    Some(step),
                );
            }
            Some(_) => {}
        }
        let reading = self.reading_of(known_at, speed, step);
        self.newest_update = Some(Timed {
            at: reading.at,
            value: speed,
        });
        let predicted = predictor_spread(speed, step, reading.widest_spread());
        self.predictor.add_reading(reading.at, speed, predicted);
        if let Some(previous) = self.previous_reading.filter(|_| enters_fits) {
            self.fit_axes(previous, reading.at, speed);
        }
        let use_of_reading = Self::use_of(repeat, &reading, head.as_ref());
        if head.is_some() && use_of_reading != ReadingUse::LeftOut {
            let applied = self.apply_reading(&reading, predicted);
            if applied.is_some() && use_of_reading == ReadingUse::Stable {
                self.device.debounce.release();
            }
            if enters_fits {
                self.reacquire_after_misses(applied.as_ref(), reading.at);
            }
        }
        if enters_fits {
            self.previous_reading = Some(Timed {
                at: reading.at,
                value: speed,
            });
        }
    }

    fn reading_of(&self, known_at: SendTime, speed: f64, step: ReadingStep) -> Reading {
        Reading {
            at: known_at.at - self.reading_delay.delay(),
            speed,
            step,
            time_spread: (self.reading_delay.age_spread().as_secs_f64()).hypot(known_at.spread),
        }
    }

    fn use_of(repeat: bool, reading: &Reading, head: Option<&FilterState>) -> ReadingUse {
        let distrusted =
            head.is_some_and(|head| {
                Acceleration::from_meters_per_second_squared(head.shown_acceleration().abs())
                    .map_or(true, |acceleration| {
                        acceleration.kilometers_per_hour_per_second()
                            >= DISTRUSTED_KILOMETERS_PER_HOUR_PER_SECOND
                    })
            });
        if distrusted {
            ReadingUse::LeftOut
        } else if repeat || reading.shows_standstill() {
            ReadingUse::Stable
        } else {
            ReadingUse::Unconfirmed
        }
    }

    fn apply_reading(&mut self, reading: &Reading, predicted: f64) -> Option<Applied> {
        let applied = self.device.filter.add_reading(*reading, &self.gears);
        let motion_at_rest = applied
            .as_ref()
            .is_some_and(|applied| applied.shows_motion_at_rest);
        let outruns =
            (self.device.standstill_at).is_some_and(|standstill| reading.outruns(standstill));
        if !motion_at_rest && !outruns {
            return applied;
        }
        self.device = DeviceTracking::default();
        self.predictor
            .start_at(reading.at, reading.speed, predicted);
        None
    }

    fn reacquire_after_misses(&mut self, applied: Option<&Applied>, at: Moment) {
        let Some(likelihood) = applied.and_then(|applied| applied.likelihood) else {
            return;
        };
        if self.device.missed_readings.starts_again_after(likelihood) {
            self.reacquire(at);
        }
    }

    fn reacquire(&mut self, at: Moment) {
        self.device.forward_axis_fit = ForwardAxisFit::default();
        let travel = self.gears.travel_at(at);
        (self.device.filter).add(Measurement::Reacquisition { at, travel }, &self.gears);
    }

    fn fit_axes(&mut self, previous: Timed<f64>, at: Moment, speed: f64) {
        let duration = at - previous.at;
        let hand_moved_since =
            (self.hand_move_end).is_some_and(|end| end > previous.at - LEVEL_HAND_MARGIN);
        let reversing = self.gears.travel_at(at) == Some(Travel::Backward);
        let filter = &mut self.device.filter;
        if duration < LEVEL_INTERVAL.as_secs_f64()
            || !filter.covers(previous.at)
            || self.device.detector.hand_moving()
            || hand_moved_since
            || reversing
        {
            return;
        }
        let Some(mean) = filter.mean_between(previous.at, at) else {
            return;
        };
        let interval = ReadingInterval {
            duration,
            acceleration: (speed - previous.value) / duration,
            mean_speed: f64::midpoint(speed, previous.value),
            mean,
        };
        if filter.head().is_none() {
            if let Some(axes) = self.device.levelling.add(interval) {
                let state =
                    FilterState::moving(at, axes, speed, interval.acceleration, self.steps.step());
                filter.start(&state, &self.gears);
            }
        } else if let Some(axis) = self.device.forward_axis_fit.add(interval) {
            filter.add(Measurement::ForwardAxis { at, axis }, &self.gears);
        }
    }

    fn add_fix(&mut self, arrival: Moment, speed: f64) {
        let Some(head) = self.device.filter.head() else {
            return;
        };
        if speed < FIX_SPEED {
            return;
        }
        let fix_scale = head.fix_scale();
        let sent = self.fix_clock.sent_at(arrival);
        if !sent.is_off_clock() && self.settled_at(sent.at) {
            (self.fix_delay).add(sent.at, speed, &self.device.record, fix_scale, None);
        }
        let fix = Fix {
            at: sent.at - self.fix_delay.delay(),
            speed,
            time_spread: self.fix_delay.time_spread().hypot(sent.spread),
        };
        self.device.filter.add(Measurement::Fix(fix), &self.gears);
    }

    fn settled_at(&self, sent: Moment) -> bool {
        !self.device.detector.hand_moving()
            && (self.hand_move_end).is_none_or(|end| sent - HAND_MOVE_SETTLING > end)
    }
}

fn predictor_spread(speed: f64, step: ReadingStep, spread: f64) -> f64 {
    if speed < ZERO_READING {
        return ZERO_READING;
    }
    step.rounding_spread().hypot(spread)
}

#[cfg(test)]
mod tests;
