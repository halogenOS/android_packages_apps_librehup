// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use super::Reading;
use crate::device_sample::GRAVITY;
use crate::filter_state::FilterState;
use crate::reading_step::ReadingStep;
use crate::test_support::moment;
use crate::vector::Vector3;

const START: f64 = 5.0;
const STEP: ReadingStep = ReadingStep::WholeKilometresPerHour;

fn reading(speed: f64) -> Reading {
    Reading {
        at: moment(START),
        speed,
        step: STEP,
        time_spread: 0.05,
    }
}

fn rest() -> FilterState {
    FilterState::at_rest(
        moment(START),
        Vector3::new(0.0, 0.0, GRAVITY),
        Vector3::ZERO,
        STEP,
    )
}

#[test]
fn a_reading_of_a_moving_vehicle_shows_motion_to_a_filter_at_rest() {
    assert!(reading(5.0).applied_to(&rest()).shows_motion_at_rest);
}

#[test]
fn a_reading_of_a_standing_vehicle_shows_no_motion_to_a_filter_at_rest() {
    assert!(!reading(0.0).applied_to(&rest()).shows_motion_at_rest);
}

#[test]
fn a_reading_outruns_a_standstill_sooner_than_the_vehicle_can_brake_to_it() {
    assert!(reading(20.0).outruns(moment(START + 1.0)));
}

#[test]
fn a_reading_does_not_outrun_a_standstill_the_vehicle_can_brake_to() {
    assert!(!reading(20.0).outruns(moment(START + 3.0)));
}

#[test]
fn a_reading_does_not_outrun_a_standstill_before_it() {
    assert!(!reading(20.0).outruns(moment(START - 1.0)));
}
