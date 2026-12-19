// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use super::ReadingPredictor;
use crate::test_support::moment;
use crate::track::Track;

const START: f64 = 5.0;
const SPREAD: f64 = 0.1;

fn track_after(first: f64, second: f64) -> Option<Track> {
    let mut predictor = ReadingPredictor::default();
    predictor.add_reading(moment(START), first, SPREAD);
    predictor.add_reading(moment(START + 1.0), second, SPREAD);
    predictor.estimate_at(moment(START + 1.0))
}

#[test]
fn a_reading_farther_than_a_vehicle_accelerates_starts_the_estimate_again_at_that_reading() {
    let track = track_after(20.0, 0.0);

    assert_eq!(
        track.map(|track| (track.speed, track.acceleration)),
        Some((0.0, 0.0))
    );
}

#[test]
fn a_reading_within_reach_of_a_vehicle_carries_the_acceleration_toward_it() {
    let track = track_after(20.0, 22.0);

    assert!(
        track.is_some_and(|track| (20.0..=22.0).contains(&track.speed)),
        "{track:?}"
    );
    assert!(
        track.is_some_and(|track| track.acceleration > 0.0),
        "{track:?}"
    );
}
