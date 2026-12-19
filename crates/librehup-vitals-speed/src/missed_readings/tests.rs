// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use super::MissedReadings;

fn at_spreads(spreads: f64) -> f64 {
    (-spreads * spreads / 2.0).exp()
}

fn starts_again(likelihoods: &[f64]) -> Vec<bool> {
    let mut missed = MissedReadings::default();
    likelihoods
        .iter()
        .map(|likelihood| missed.starts_again_after(*likelihood))
        .collect()
}

#[test]
fn three_of_the_five_latest_readings_beyond_three_spreads_start_the_filter_again_once() {
    let outside = at_spreads(3.1);

    assert_eq!(
        starts_again(&[outside, 1.0, outside, outside, outside, outside]),
        [false, false, false, true, false, false]
    );
}

#[test]
fn readings_within_three_spreads_never_start_the_filter_again() {
    assert_eq!(starts_again(&[at_spreads(2.9); 8]), [false; 8]);
}

#[test]
fn readings_beyond_three_spreads_that_are_spread_out_over_more_than_five_readings_leave_the_filter_running()
 {
    let outside = at_spreads(3.1);

    assert_eq!(
        starts_again(&[outside, 1.0, 1.0, 1.0, outside, 1.0, 1.0, 1.0, outside]),
        [false; 9]
    );
}
