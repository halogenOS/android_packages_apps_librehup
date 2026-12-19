// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use super::{ReadingCadence, VehicleValue};
use crate::send_clock::SendTime;
use crate::test_support::moment;

const START: f64 = 1.0;
const PERIOD: f64 = 0.5;

fn sent(count: i32) -> SendTime {
    SendTime {
        at: moment(START + f64::from(count) * PERIOD),
        count,
        spread: 0.0,
    }
}

fn kinds(speeds: &[f64]) -> Vec<VehicleValue> {
    let mut cadence = ReadingCadence::default();
    (0..)
        .zip(speeds)
        .map(|(count, speed)| cadence.add(sent(count), *speed))
        .collect()
}

fn change(count: i32) -> VehicleValue {
    VehicleValue::Change(sent(count))
}

fn repeat(count: i32) -> VehicleValue {
    VehicleValue::Repeat(sent(count))
}

#[test]
fn the_second_message_of_each_update_of_a_vehicle_that_sends_it_twice_is_a_copy() {
    assert_eq!(
        kinds(&[1.0, 1.0, 2.0, 2.0, 3.0, 3.0, 4.0, 4.0]),
        [
            change(0),
            VehicleValue::Copy,
            change(2),
            VehicleValue::Copy,
            change(4),
            VehicleValue::Copy,
            change(6),
            VehicleValue::Copy
        ],
    );
}

#[test]
fn a_value_held_over_updates_sent_twice_repeats_once_per_update_known_at_the_message_before_it() {
    let kinds = kinds(&[1.0, 1.0, 2.0, 2.0, 3.0, 3.0, 4.0, 4.0, 4.0, 4.0, 4.0, 4.0]);

    assert_eq!(
        kinds[8..],
        [
            VehicleValue::Copy,
            repeat(8),
            VehicleValue::Copy,
            repeat(10)
        ]
    );
}

#[test]
fn every_message_of_a_held_value_repeats_on_a_vehicle_whose_every_message_is_an_update() {
    let kinds = kinds(&[1.0, 2.0, 3.0, 4.0, 5.0, 5.0, 5.0]);

    assert_eq!(kinds[4..], [change(4), repeat(5), repeat(6)]);
}

#[test]
fn a_held_value_before_the_cadence_is_known_counts_as_a_copy() {
    assert_eq!(
        kinds(&[1.0, 1.0, 1.0]),
        [change(0), VehicleValue::Copy, VehicleValue::Copy]
    );
}

#[test]
fn the_cadence_follows_a_vehicle_that_starts_to_send_each_update_twice_once_the_newest_runs_all_show_it()
 {
    let single = [1.0, 2.0, 3.0, 4.0];
    let doubled = (10..28).flat_map(|speed| [f64::from(speed); 2]);
    let speeds: Vec<f64> = single
        .into_iter()
        .chain(doubled)
        .chain([27.0, 27.0])
        .collect();
    let kinds = kinds(&speeds);

    assert_eq!(kinds[kinds.len() - 2..], [VehicleValue::Copy, repeat(40)]);
}
