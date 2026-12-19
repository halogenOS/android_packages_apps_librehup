// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use super::{ReadingStep, ReadingStepLearner};

const MILE_PER_HOUR: f64 = 0.447_04;
const KILOMETRES_PER_HOUR: f64 = 3.6;

fn learned(speeds: impl IntoIterator<Item = f64>) -> ReadingStep {
    let mut learner = ReadingStepLearner::default();
    for speed in speeds {
        learner.add(speed);
    }
    learner.step()
}

fn miles_per_hour(speeds: &[f64]) -> Vec<f64> {
    speeds.iter().map(|speed| speed * MILE_PER_HOUR).collect()
}

fn kilometres_per_hour(speeds: &[f64]) -> Vec<f64> {
    speeds
        .iter()
        .map(|speed| speed / KILOMETRES_PER_HOUR)
        .collect()
}

#[test]
fn the_step_is_the_largest_that_every_speed_is_a_multiple_of() {
    let cases = [
        (
            miles_per_hour(&[10.0, 20.0, 30.0, 40.0, 50.0, 60.0]),
            ReadingStep::WholeMilesPerHour,
        ),
        (
            kilometres_per_hour(&[20.0, 30.0, 40.0, 50.0, 60.0, 70.0]),
            ReadingStep::WholeKilometresPerHour,
        ),
        (
            miles_per_hour(&[10.1, 20.3, 30.7, 40.2, 50.9, 60.4]),
            ReadingStep::TenthMilesPerHour,
        ),
        (
            kilometres_per_hour(&[20.1, 30.4, 40.7, 50.2, 60.9, 70.3]),
            ReadingStep::TenthKilometresPerHour,
        ),
        (
            vec![1.23, 2.34, 3.45, 4.56, 5.67, 6.78],
            ReadingStep::CentimetresPerSecond,
        ),
        (
            vec![1.234, 2.345, 3.456, 4.567, 5.678, 6.789],
            ReadingStep::MillimetresPerSecond,
        ),
    ];
    for (speeds, step) in cases {
        assert_eq!(learned(speeds.iter().copied()), step, "{speeds:?}");
    }
}

#[test]
fn the_step_stays_at_whole_kilometres_per_hour_until_six_different_speeds_arrived() {
    let repeated = miles_per_hour(&[10.0, 20.0, 30.0, 40.0, 50.0, 10.0, 20.0, 30.0, 40.0, 50.0]);
    assert_eq!(learned(repeated), ReadingStep::WholeKilometresPerHour);
}

#[test]
fn a_standing_or_a_reversing_speed_does_not_count() {
    let mut speeds = miles_per_hour(&[10.0, 20.0, 30.0, 40.0, 50.0]);
    speeds.extend([0.0, -MILE_PER_HOUR]);
    assert_eq!(learned(speeds), ReadingStep::WholeKilometresPerHour);
}

#[test]
fn a_later_speed_off_the_step_moves_it_to_a_finer_one() {
    let speeds = miles_per_hour(&[10.0, 20.0, 30.0, 40.0, 50.0, 60.0, 70.5]);
    assert_eq!(learned(speeds), ReadingStep::TenthMilesPerHour);
}
