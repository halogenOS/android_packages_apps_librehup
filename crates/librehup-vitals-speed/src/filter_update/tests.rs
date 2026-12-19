// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::ops::RangeInclusive;

use crate::device_sample::GRAVITY;
use crate::error_state::{Block, Covariance, error_row};
use crate::filter_state::FilterState;
use crate::measurement::Applied;
use crate::normal;
use crate::reading_step::ReadingStep;
use crate::test_support::moment;
use crate::vector::Vector3;

const OTHER_VARIANCE: f64 = 1e-4;
const INTEGRATION_SPREADS: f64 = 10.0;
const INTEGRATION_STEPS: u32 = 20_000;

#[derive(Clone, Debug)]
struct Interval {
    predicted: f64,
    range: RangeInclusive<f64>,
    noise_variance: f64,
}

#[derive(Clone, Copy, Debug)]
struct Moments {
    mean: f64,
    variance: f64,
    probability: f64,
}

const OFFSET: usize = Block::Offset.index();
const SCALE: usize = Block::Scale.index();

fn state(offset_variance: f64) -> FilterState {
    let covariance = Covariance::from_fn(|row, column| match (row == column, row == OFFSET) {
        (false, _) => 0.0,
        (true, true) => offset_variance,
        (true, false) => OTHER_VARIANCE,
    });
    FilterState {
        covariance,
        ..FilterState::at_rest(
            moment(0.0),
            Vector3::new(0.0, 0.0, GRAVITY),
            Vector3::ZERO,
            ReadingStep::WholeKilometresPerHour,
        )
    }
}

fn updated_within(state: &FilterState, interval: &Interval) -> Applied {
    let sensitivity = error_row(|row| row[(0, OFFSET)] = 1.0);
    state.updated_within(
        &sensitivity,
        interval.predicted,
        &interval.range,
        interval.noise_variance,
    )
}

fn integrated(variance: f64, interval: &Interval) -> Moments {
    let spread = variance.sqrt();
    let noise = interval.noise_variance.sqrt();
    let width = 2.0 * INTEGRATION_SPREADS * spread / f64::from(INTEGRATION_STEPS);
    let (mut mass, mut first, mut second) = (0.0, 0.0, 0.0);
    for index in 0..=INTEGRATION_STEPS {
        let error = -INTEGRATION_SPREADS * spread + f64::from(index) * width;
        let weight = if index == 0 || index == INTEGRATION_STEPS {
            1.0
        } else if index % 2 == 1 {
            4.0
        } else {
            2.0
        };
        let measured = interval.predicted + error;
        let inside = normal::cumulative((interval.range.end() - measured) / noise)
            - normal::cumulative((interval.range.start() - measured) / noise);
        let density = weight * normal::density(error / spread) / spread * inside;
        mass += density;
        first += density * error;
        second += density * error * error;
    }
    let mean = first / mass;
    Moments {
        mean,
        variance: second / mass - mean * mean,
        probability: mass * width / 3.0,
    }
}

fn centred(variance: f64, interval: &Interval) -> Moments {
    let half = (interval.range.end() - interval.range.start()) / 2.0;
    let range = interval.predicted - half..=interval.predicted + half;
    integrated(
        variance,
        &Interval {
            range,
            ..interval.clone()
        },
    )
}

fn interval(predicted: f64, range: RangeInclusive<f64>, noise_variance: f64) -> Interval {
    Interval {
        predicted,
        range,
        noise_variance,
    }
}

#[test]
fn the_update_matches_the_mean_and_the_variance_of_the_truncated_normal_and_its_likelihood_relative_to_a_centred_range()
 {
    let cases = [
        (0.04, interval(10.0, 9.9..=10.3, 0.0009)),
        (0.04, interval(10.0, 10.2..=10.5, 0.0009)),
        (0.04, interval(10.0, 10.6..=10.9, 0.0009)),
        (0.01, interval(3.0, 2.0..=2.9, 0.0025)),
        (1e-4, interval(10.0, 9.5..=10.5, 0.0009)),
    ];
    for (variance, interval) in cases {
        let prior = state(variance);
        let update = updated_within(&prior, &interval);
        let expected = integrated(variance, &interval);
        let likelihood = expected.probability / centred(variance, &interval).probability;
        let message = format!("{interval:?} with a prior variance of {variance}");

        assert!(
            (update.state.offset - expected.mean).abs() < 1e-7,
            "{message}"
        );
        assert!(
            (update.state.covariance[(OFFSET, OFFSET)] - expected.variance).abs() < 1e-9,
            "{message}"
        );
        assert!(
            update
                .likelihood
                .is_some_and(|found| (found - likelihood).abs() < 1e-9),
            "{message}"
        );
        assert!(
            update.state.scale.total_cmp(&prior.scale).is_eq(),
            "{message}"
        );
        assert!(
            update.state.covariance[(SCALE, SCALE)]
                .total_cmp(&OTHER_VARIANCE)
                .is_eq(),
            "{message}"
        );
    }
}

#[test]
fn an_interval_of_negligible_likelihood_updates_as_a_point_at_its_middle() {
    let variance = 0.01;
    let interval = interval(0.0, 5.0..=6.0, 1e-4);
    let update = updated_within(&state(variance), &interval);
    let width = interval.range.end() - interval.range.start();
    let gain = variance / (variance + width * width / 12.0 + interval.noise_variance);

    assert!(
        update
            .likelihood
            .is_some_and(|likelihood| likelihood < 1e-9),
        "{:?}",
        update.likelihood
    );
    assert!((update.state.offset - gain * 5.5).abs() < 1e-12);
    assert!((update.state.covariance[(OFFSET, OFFSET)] - variance * (1.0 - gain)).abs() < 1e-12);
}

#[test]
fn a_prediction_without_uncertainty_leaves_the_state_as_it_is() {
    let prior = state(0.0);
    let update = updated_within(&prior, &interval(10.0, 12.0..=13.0, 0.0009));

    assert_eq!(update.state, prior);
    assert_eq!(update.likelihood, Some(1.0));
}
