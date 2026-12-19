// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_aap_protocol::Message;
use librehup_aap_sensors::Event;
use librehup_vehicle_data::{
    Daylight, InvalidValue, Sensor, Speed, VehicleData, VehicleDataState, VehicleReadings,
};

use super::support::{BATCH, Harness, RESPONSE, batch, bool_field, int32_field};

const NIGHT_MODE: i32 = 10;
const SPEED: i32 = 3;

fn night_mode_batch(readings: &[Vec<u8>]) -> Vec<u8> {
    batch(10, readings)
}

fn daylight_after(readings: &[Vec<u8>]) -> Option<VehicleReadings> {
    let mut harness = Harness::accepted(&[NIGHT_MODE]);
    assert_eq!(harness.events(BATCH, &night_mode_batch(readings)), []);
    harness.readings_changed()
}

fn reading(daylight: Daylight) -> VehicleReadings {
    VehicleReadings {
        daylight: Some(daylight),
        vitals: VehicleDataState::NothingSent,
        speed_track: None,
    }
}

#[test]
fn night_mode_is_requested_before_every_other_sensor() {
    let mut harness = Harness::new(&[21, 3, 1, NIGHT_MODE, 8]);
    let (messages, events) = harness.open();

    assert_eq!(events, []);
    assert_eq!(
        messages.first(),
        Some(&Message::new(4, 0x8001, false, true, vec![8, 10, 16, 0]))
    );
    assert_eq!(messages.len(), 5);
}

#[test]
fn the_newest_reading_of_a_batch_sets_day_or_night() {
    let night = bool_field(1, true);
    let day = bool_field(1, false);

    assert_eq!(
        daylight_after(&[night.clone(), day.clone()]),
        Some(reading(Daylight::Day))
    );
    assert_eq!(
        daylight_after(&[day, night]),
        Some(reading(Daylight::Night))
    );
}

#[test]
fn a_newest_reading_without_a_value_leaves_the_one_before_it_in_force() {
    assert_eq!(
        daylight_after(&[bool_field(1, true), Vec::new()]),
        Some(reading(Daylight::Night))
    );
    assert_eq!(
        daylight_after(&[Vec::new()]),
        Some(VehicleReadings::default())
    );
}

#[test]
fn a_refused_night_mode_request_leaves_the_reading_absent() -> Result<(), InvalidValue> {
    let mut harness = Harness::new(&[NIGHT_MODE, SPEED]);
    let _requests = harness.open();
    assert_eq!(
        harness.events(RESPONSE, &[8, 2]),
        [Event::Refused {
            sensor: Some(Sensor::NightMode),
            status: Some(2),
        }]
    );
    assert_eq!(harness.events(RESPONSE, &[8, 0]), []);

    let body = [
        night_mode_batch(&[bool_field(1, true)]),
        batch(3, &[int32_field(1, 12_500)]),
    ]
    .concat();
    assert_eq!(harness.events(BATCH, &body), []);
    assert_eq!(
        harness.readings_changed(),
        Some(VehicleReadings {
            daylight: None,
            vitals: VehicleDataState::Latest(VehicleData {
                speed: Some(Speed::new(45.0)?),
                ..VehicleData::default()
            }),
            speed_track: None,
        })
    );
    Ok(())
}
