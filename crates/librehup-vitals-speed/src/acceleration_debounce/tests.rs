// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use super::AccelerationDebounce;
use crate::test_support::moment;
use crate::time::Moment;

const ONE_KILOMETRE_PER_HOUR_PER_SECOND: f64 = 1.0 / 3.6;

fn at(milliseconds: u32) -> Moment {
    moment(f64::from(milliseconds) / 1000.0)
}

#[test]
fn the_speed_added_by_a_new_acceleration_is_held_back_until_a_stable_reading_releases_it() {
    let mut debounce = AccelerationDebounce::default();
    debounce.add(at(0), ONE_KILOMETRE_PER_HOUR_PER_SECOND);
    debounce.add(at(250), ONE_KILOMETRE_PER_HOUR_PER_SECOND);

    assert!(!debounce.passed());
    assert!((debounce.held_back() - ONE_KILOMETRE_PER_HOUR_PER_SECOND * 0.25).abs() < 1e-12);
    debounce.release();
    assert_eq!(debounce.held_back(), 0.0);
    debounce.add(at(300), ONE_KILOMETRE_PER_HOUR_PER_SECOND);
    assert!((debounce.held_back() - ONE_KILOMETRE_PER_HOUR_PER_SECOND * 0.05).abs() < 1e-12);
}

#[test]
fn an_acceleration_that_keeps_its_direction_for_half_a_second_at_one_kilometre_per_hour_per_second_is_shown()
 {
    let mut debounce = AccelerationDebounce::default();
    for milliseconds in [0, 250, 499] {
        debounce.add(at(milliseconds), ONE_KILOMETRE_PER_HOUR_PER_SECOND);
    }

    assert!(!debounce.passed());
    debounce.add(at(500), ONE_KILOMETRE_PER_HOUR_PER_SECOND);
    assert!(debounce.passed());
    assert_eq!(debounce.held_back(), 0.0);
}

#[test]
fn a_change_of_direction_starts_the_wait_again() {
    let mut debounce = AccelerationDebounce::default();
    debounce.add(at(0), ONE_KILOMETRE_PER_HOUR_PER_SECOND);
    debounce.add(at(400), ONE_KILOMETRE_PER_HOUR_PER_SECOND);
    debounce.add(at(450), -ONE_KILOMETRE_PER_HOUR_PER_SECOND);
    debounce.add(at(700), -ONE_KILOMETRE_PER_HOUR_PER_SECOND);

    assert!(!debounce.passed());
}
