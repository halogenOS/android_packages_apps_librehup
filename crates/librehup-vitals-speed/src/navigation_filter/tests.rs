// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use super::{NavigationFilter, SampleTurns};
use crate::device_sample::{DeviceSample, GRAVITY};
use crate::error_state::STATE_SIZE;
use crate::filter_state::FilterState;
use crate::gear_log::GearLog;
use crate::measurement::{Fix, Measurement, Reading, Standstill};
use crate::reading_step::ReadingStep;
use crate::test_support::moment;
use crate::time::Moment;
use crate::vector::Vector3;

const START: f64 = 10.0;
const SAMPLE_PERIOD: f64 = 0.01;
const ACCELERATION: f64 = 1.5;
const RATE: Vector3 = Vector3::new(0.001, -0.002, 0.003);
const STANDING_SAMPLES: u32 = 100;
const START_INDEX: u32 = 20;
const SAMPLES: u32 = 500;
const STILL_TURNS: SampleTurns = SampleTurns {
    hand: None,
    against_travel: 0.0,
};

fn seconds_of(index: u32) -> f64 {
    START + SAMPLE_PERIOD * f64::from(index)
}

fn time_of(index: u32) -> Moment {
    moment(seconds_of(index))
}

fn sample(index: u32) -> DeviceSample {
    let forward = if index < STANDING_SAMPLES {
        0.0
    } else {
        ACCELERATION
    };
    DeviceSample {
        at: time_of(index),
        force: Vector3::new(forward, 0.0, GRAVITY),
        rate: RATE,
    }
}

fn start_state(index: u32) -> FilterState {
    FilterState::at_rest(
        time_of(index),
        Vector3::new(0.0, 0.0, GRAVITY),
        Vector3::ZERO,
        ReadingStep::WholeKilometresPerHour,
    )
}

fn reading(index: u32, offset: u32) -> Reading {
    let seconds = seconds_of(index) + f64::from(offset) / 1000.0;
    Reading {
        at: moment(seconds),
        speed: ACCELERATION * (seconds - seconds_of(STANDING_SAMPLES)),
        step: ReadingStep::WholeKilometresPerHour,
        time_spread: 0.05,
    }
}

fn standstill(seconds: f64, gyroscope_rate: Option<Vector3>) -> Measurement {
    Measurement::Standstill(Standstill {
        at: moment(seconds),
        gyroscope_rate,
        rate_spread: 0.001,
    })
}

fn measurements() -> Vec<Measurement> {
    vec![
        standstill(seconds_of(40) + 0.003, Some(RATE)),
        standstill(seconds_of(80) + 0.005, None),
        Measurement::Reading(reading(180, 4)),
        Measurement::Reading(reading(260, 7)),
        Measurement::Fix(Fix {
            at: moment(seconds_of(300) + 0.002),
            speed: 3.2,
            time_spread: 0.1,
        }),
        Measurement::Reading(reading(340, 1)),
        Measurement::Reading(reading(420, 6)),
    ]
}

fn started_filter(
    samples: u32,
    mut add_measurements: impl FnMut(&mut NavigationFilter, &GearLog, u32),
) -> (NavigationFilter, GearLog) {
    let gears = GearLog::default();
    let mut filter = NavigationFilter::default();
    let add_sample = |filter: &mut NavigationFilter, index| {
        let growth = filter.add_sample(sample(index), STILL_TURNS, &gears);
        assert!(growth.is_finite(), "growth {growth} at sample {index}");
    };
    for index in 0..=START_INDEX {
        add_sample(&mut filter, index);
    }
    filter.start(&start_state(START_INDEX), &gears);
    for index in START_INDEX + 1..samples {
        add_sample(&mut filter, index);
        add_measurements(&mut filter, &gears, index);
    }
    (filter, gears)
}

fn add(filter: &mut NavigationFilter, measurement: Measurement, gears: &GearLog) {
    match measurement {
        Measurement::Reading(reading) => {
            assert!(filter.add_reading(reading, gears).is_some(), "{reading:?}");
        }
        other => filter.add(other, gears),
    }
}

fn values(state: &FilterState) -> Vec<f64> {
    let vectors = [
        state.attitude.x,
        state.attitude.y,
        state.attitude.z,
        state.accelerometer_bias,
        state.gyroscope_bias,
        state.lever_arm,
        state.force,
    ];
    let scalars = [
        state.velocity.x,
        state.velocity.y,
        state.heading.unwrap_or(f64::NAN),
        state.scale,
        state.offset,
        state.speedometer_scale,
        state.sideslip,
        state.turn_rate,
        state.level_turn_rate.x,
        state.level_turn_rate.y,
        state.acceleration,
    ];
    let covariance =
        (0..STATE_SIZE).flat_map(|row| (0..STATE_SIZE).map(move |column| (row, column)));
    (vectors.iter().flat_map(|vector| vector.axes()))
        .chain(scalars)
        .chain(covariance.map(|entry| state.covariance[entry]))
        .collect()
}

#[test]
fn measurements_applied_late_give_the_head_of_measurements_applied_at_their_times() {
    let (in_order, _) = started_filter(SAMPLES, |filter, gears, index| {
        let (from, to) = (time_of(index), time_of(index + 1));
        for measurement in measurements()
            .into_iter()
            .filter(|measurement| from <= measurement.at() && measurement.at() < to)
        {
            add(filter, measurement, gears);
        }
    });
    let (mut late, gears) = started_filter(SAMPLES, |_, _, _| {});
    for measurement in measurements().into_iter().rev() {
        add(&mut late, measurement, &gears);
    }

    let (Some(expected), Some(actual)) = (in_order.head(), late.head()) else {
        panic!("a started filter has a head");
    };
    assert_eq!(expected.at, actual.at);
    assert_eq!(expected.calibrations, actual.calibrations);
    assert!(expected.heading.is_some());
    for (index, (want, got)) in values(expected).into_iter().zip(values(actual)).enumerate() {
        assert!(
            (want - got).abs() <= 1e-12,
            "value {index}: {want} against {got}"
        );
    }
}

#[test]
fn a_reading_that_arrives_late_returns_its_likelihood() {
    let (mut filter, gears) = started_filter(SAMPLES, |_, _, _| {});

    let applied = filter.add_reading(reading(420, 6), &gears);
    assert!(applied.is_some_and(|applied| applied.likelihood.is_some()));
}

#[test]
fn a_measurement_older_than_the_stored_samples_is_dropped() {
    let (mut filter, gears) = started_filter(900, |_, _, _| {});
    let head = filter.head().cloned();

    assert!(filter.add_reading(reading(200, 4), &gears).is_none());
    assert_eq!(filter.head(), head.as_ref());
}

#[test]
fn a_measurement_before_the_start_of_the_filter_is_dropped_and_one_at_the_start_applies() {
    let (mut filter, gears) = started_filter(SAMPLES, |_, _, _| {});
    let head = filter.head().cloned();

    filter.add(standstill(seconds_of(5), None), &gears);
    assert_eq!(filter.head(), head.as_ref());
    filter.add(standstill(seconds_of(START_INDEX), None), &gears);
    assert_ne!(filter.head(), head.as_ref());
}

#[test]
fn a_filter_before_its_start_has_no_head() {
    let gears = GearLog::default();
    let mut filter = NavigationFilter::default();

    assert_eq!(filter.add_sample(sample(0), STILL_TURNS, &gears), 0.0);
    assert_eq!(filter.head(), None);
    assert!(filter.add_reading(reading(0, 0), &gears).is_none());
}
