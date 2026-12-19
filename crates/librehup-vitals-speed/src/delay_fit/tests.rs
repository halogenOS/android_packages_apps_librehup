// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::f64::consts::TAU;
use std::time::Duration;

use super::{DelayFit, DelayPrior};
use crate::device_speed_record::DeviceSpeedRecord;
use crate::estimator::{FIX_DELAY, READING_DELAY};
use crate::reading_step::ReadingStep;
use crate::test_support::moment;

const START: f64 = 1.0;
const SAMPLE_PERIOD: f64 = 0.01;
const TRIP_SAMPLES: u32 = 10_000;
const FIRST_SENT: f64 = START + 4.0;
const READINGS: u32 = 90;
const SCALE: f64 = 1.03;
const CANDIDATE_STEP: Duration = Duration::from_millis(50);

fn device_speed(seconds: f64) -> f64 {
    12.0 + 4.0 * (TAU * seconds / 9.0).sin() + 2.0 * (TAU * seconds / 4.3).sin()
}

fn record() -> DeviceSpeedRecord {
    let mut record = DeviceSpeedRecord::default();
    let mut previous = device_speed(0.0);
    for index in 0..=TRIP_SAMPLES {
        let time = SAMPLE_PERIOD * f64::from(index);
        let speed = device_speed(time);
        record.add(moment(START + time), speed - previous);
        previous = speed;
    }
    record
}

fn fed(prior: DelayPrior, delay: Duration, step: Option<ReadingStep>, count: u32) -> DelayFit {
    let record = record();
    let mut fit = DelayFit::new(prior);
    for index in 0..count {
        let sent = FIRST_SENT + f64::from(index);
        let shown = SCALE * device_speed(sent - delay.as_secs_f64() - START);
        let speed = step.map_or(shown, |step| (shown / step.size()).round() * step.size());
        fit.add(moment(sent), speed, &record, SCALE, step);
    }
    fit
}

#[test]
fn the_delay_is_found_within_one_step_of_the_candidates() {
    for delay in [400, 1370, 2100].map(Duration::from_millis) {
        let found = fed(READING_DELAY, delay, None, READINGS).delay();

        assert!(
            found.abs_diff(delay) <= CANDIDATE_STEP,
            "{found:?} for {delay:?}"
        );
    }
}

#[test]
fn the_delay_of_speeds_rounded_to_whole_kilometres_per_hour_is_found_within_one_step() {
    for delay in [620, 1404].map(Duration::from_millis) {
        let found = fed(
            READING_DELAY,
            delay,
            Some(ReadingStep::WholeKilometresPerHour),
            READINGS,
        )
        .delay();

        assert!(
            found.abs_diff(delay) <= CANDIDATE_STEP,
            "{found:?} for {delay:?}"
        );
    }
}

#[test]
fn speeds_that_arrive_without_an_age_spread_keep_the_floor_of_the_age_spread() {
    let fit = fed(READING_DELAY, Duration::from_millis(1200), None, READINGS);

    assert_eq!(fit.age_spread(), Duration::from_millis(30));
}

#[test]
fn the_delay_stays_at_its_prior_until_the_fit_has_the_weight_of_five_intervals() {
    let delay = Duration::from_millis(400);

    assert_eq!(
        fed(READING_DELAY, delay, None, 6).delay(),
        Duration::from_secs(1)
    );
    assert!(fed(READING_DELAY, delay, None, 7).delay() < Duration::from_secs(1));
}

#[test]
fn a_vehicle_speed_delay_at_the_longest_candidate_is_found_closer_than_one_step() {
    let delay = READING_DELAY.longest;
    let found = fed(READING_DELAY, delay, None, READINGS).delay();

    assert!(
        found.abs_diff(delay) < CANDIDATE_STEP,
        "{found:?} for {delay:?}"
    );
}

#[test]
fn a_fix_speed_delay_at_the_longest_candidate_is_found_closer_than_one_step() {
    let delay = FIX_DELAY.longest;
    let found = fed(FIX_DELAY, delay, None, READINGS).delay();

    assert!(
        found.abs_diff(delay) < CANDIDATE_STEP,
        "{found:?} for {delay:?}"
    );
}
