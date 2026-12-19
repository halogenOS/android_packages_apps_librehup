// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::time::{Duration, Instant};

use librehup_vehicle_apps::SpeedUnit;

use super::SpeedCount;
use crate::shown::{ShownSpeed, ShownSpeedTrack};
use crate::units::Figure;

const TRACK_PERIOD: Duration = Duration::from_millis(50);

fn speed(reading: f64, track: Option<(Instant, f64)>) -> ShownSpeed {
    ShownSpeed {
        figure: Figure::of(reading, SpeedUnit::KilometersPerHour),
        meters_per_second: reading / 3.6,
        track: track.map(|(at, speed)| ShownSpeedTrack {
            at,
            speed,
            rate: 0.0,
            acceleration: 0.0,
        }),
    }
}

fn figure(count: &mut SpeedCount, speed: Option<ShownSpeed>) -> Option<f64> {
    count.count(speed).map(|speed| speed.figure.value.get())
}

fn follow(count: &mut SpeedCount, start: Instant, speeds: &[f64]) -> Vec<Option<f64>> {
    (0..)
        .zip(speeds)
        .map(|(index, track)| {
            let at = start + TRACK_PERIOD * index;
            figure(count, Some(speed(track.round(), Some((at, *track)))))
        })
        .collect()
}

#[test]
fn the_figure_counts_from_the_reading_shown_toward_the_track_at_most_sixty_numbers_a_second() {
    let start = Instant::now();
    let mut count = SpeedCount::default();
    assert_eq!(figure(&mut count, Some(speed(30.0, None))), Some(30.0));

    let figures: Vec<f64> = follow(&mut count, start, &[50.0; 20])
        .into_iter()
        .flatten()
        .collect();
    assert_eq!(
        figures,
        [
            31.0, 34.0, 37.0, 40.0, 43.0, 46.0, 49.0, 50.0, 50.0, 50.0, 50.0, 50.0, 50.0, 50.0,
            50.0, 50.0, 50.0, 50.0, 50.0, 50.0
        ]
    );
}

#[test]
fn a_speed_that_wavers_between_49_3_and_49_7_never_flickers_the_figure() {
    let start = Instant::now();
    let mut count = SpeedCount::default();
    let wavering: Vec<f64> = (0..40)
        .map(|index| if index % 2 == 0 { 49.3 } else { 49.7 })
        .collect();

    assert_eq!(follow(&mut count, start, &wavering), [Some(49.0); 40]);
}

#[test]
fn the_figure_moves_past_the_half_step_between_two_numbers_only_beyond_the_margin() {
    let start = Instant::now();
    let mut count = SpeedCount::default();
    assert_eq!(follow(&mut count, start, &[50.0]), [Some(50.0)]);

    let mut at = start;
    for (track, shown) in [(50.7, 50.0), (50.8, 51.0), (50.3, 51.0), (50.2, 50.0)] {
        at += Duration::from_secs(1);
        assert_eq!(
            figure(&mut count, Some(speed(track, Some((at, track))))),
            Some(shown),
            "{track}"
        );
    }
}

#[test]
fn a_new_track_carries_the_figure_and_the_count_goes_on_from_it() {
    let start = Instant::now();
    let mut count = SpeedCount::default();

    assert_eq!(
        follow(&mut count, start, &[50.0, 70.0, 70.0]),
        [Some(50.0), Some(53.0), Some(56.0)]
    );
}

#[test]
fn the_same_track_shown_again_leaves_the_figure_where_it_is() {
    let start = Instant::now();
    let mut count = SpeedCount::default();
    let jumped = Some(speed(70.0, Some((start + TRACK_PERIOD, 70.0))));
    assert_eq!(follow(&mut count, start, &[50.0]), [Some(50.0)]);

    assert_eq!(
        [figure(&mut count, jumped), figure(&mut count, jumped)],
        [Some(53.0); 2]
    );
}

#[test]
fn a_reading_without_a_track_shows_its_rounded_value_at_once() {
    let start = Instant::now();
    let mut count = SpeedCount::default();
    assert_eq!(follow(&mut count, start, &[50.0]), [Some(50.0)]);

    assert_eq!(figure(&mut count, Some(speed(70.4, None))), Some(70.0));
}

#[test]
fn a_track_after_a_missing_speed_starts_at_its_own_rounded_value() {
    let start = Instant::now();
    let mut count = SpeedCount::default();
    assert_eq!(follow(&mut count, start, &[50.0]), [Some(50.0)]);
    assert_eq!(figure(&mut count, None), None);

    let back = speed(80.0, Some((start + Duration::from_secs(2), 80.2)));
    assert_eq!(figure(&mut count, Some(back)), Some(80.0));
}
