// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use super::{MotionDetector, MotionEvent, SampleContext};
use crate::device_sample::{DeviceSample, GRAVITY};
use crate::test_support::{Random, moment};
use crate::vector::Vector3;

const START: f64 = 5.0;
const SAMPLE_PERIOD: f64 = 0.01;
const SAMPLES: u32 = 300;
const SEED: u64 = 7;
const STILL_BEFORE: f64 = 0.5;
const RATE_NOISE: f64 = 0.007;
const LARGEST_SHARE_BEYOND: f64 = 0.05;
const STEADY_TURN: f64 = 0.2;
const UP: Vector3 = Vector3::new(0.0, 0.0, 1.0);

fn context(sample: &DeviceSample) -> SampleContext {
    SampleContext {
        gyroscope_bias: Vector3::ZERO,
        up: UP,
        turn_rate: sample.rate.dot(UP),
        turn_of_velocity: 0.0,
        turn_of_travel: 0.0,
        speed: 0.0,
        reading_zero: true,
    }
}

fn feed<T>(
    mut rate: impl FnMut() -> Vector3,
    observe: impl Fn(&MotionDetector, Vec<MotionEvent>) -> T,
) -> Vec<T> {
    let mut detector = MotionDetector::default();
    (0..SAMPLES)
        .map(|index| {
            let sample = DeviceSample {
                at: moment(START + SAMPLE_PERIOD * f64::from(index)),
                force: UP * GRAVITY,
                rate: rate(),
            };
            let events = detector.add(&sample, &context(&sample));
            observe(&detector, events)
        })
        .collect()
}

#[test]
fn a_standstill_is_confirmed_only_where_samples_cover_the_window_before_it() {
    let standings: Vec<MotionEvent> = feed(|| Vector3::ZERO, |_, events| events)
        .into_iter()
        .flatten()
        .collect();
    let first = standings.iter().find_map(|event| match event {
        MotionEvent::Standing(standing) => Some(standing.at),
        MotionEvent::HandMoveStarted { .. } | MotionEvent::HandMoveEnded(_) => None,
    });

    assert!(
        first.is_some_and(|at| at >= moment(START + STILL_BEFORE)),
        "{first:?}"
    );
}

#[test]
fn a_gyroscope_that_only_shakes_shows_no_turn_beyond_its_shaking_at_most_samples() {
    let mut random = Random::new(SEED);
    let beyond = feed(
        || Vector3::new(random.normal(), random.normal(), random.normal()) * RATE_NOISE,
        |detector, _| detector.turn_beyond_shaking() > 0.0,
    );
    let count = beyond.iter().filter(|beyond| **beyond).count();

    assert!(
        crate::numbers::real(count) < f64::from(SAMPLES) * LARGEST_SHARE_BEYOND,
        "{count} of {SAMPLES}"
    );
}

#[test]
fn a_device_turning_in_a_standing_vehicle_shows_a_turn_beyond_its_shaking() {
    let turn = feed(
        || Vector3::new(0.0, 0.0, STEADY_TURN),
        |detector, _| detector.turn_beyond_shaking(),
    )
    .pop();

    assert!(
        turn.is_some_and(|turn| turn > STEADY_TURN / 2.0),
        "{turn:?}"
    );
}
