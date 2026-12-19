// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

use librehup_vehicle_data::{
    Daylight, Gear, InvalidValue, Sensor, SensorAvailability, SensorValues, Speed, VehicleData,
    VehicleDataState, VehicleReadings, vehicle_data_flow,
};

fn daylight_of(readings: Option<VehicleReadings>) -> Option<Daylight> {
    readings.and_then(|readings| readings.daylight)
}

#[test]
fn the_night_mode_reading_is_carried_beside_speed_and_gear() -> Result<(), InvalidValue> {
    let (publisher, mut subscriber) = vehicle_data_flow();
    publisher.publish(SensorValues::Speed {
        speed: Speed::new(52.0)?,
        cruise_control: None,
    });
    publisher.publish(SensorValues::NightMode(Daylight::Day));
    publisher.publish(SensorValues::Gear(Gear::Drive));

    assert_eq!(
        subscriber.changed(),
        Some(VehicleReadings {
            daylight: Some(Daylight::Day),
            vitals: VehicleDataState::Latest(VehicleData {
                speed: Some(Speed::new(52.0)?),
                gear: Some(Gear::Drive),
                ..VehicleData::default()
            }),
            speed_track: None,
        })
    );
    Ok(())
}

#[test]
fn a_night_mode_reading_alone_leaves_the_vitals_unsent() {
    let (publisher, mut subscriber) = vehicle_data_flow();
    publisher.publish(SensorValues::NightMode(Daylight::Day));

    assert_eq!(
        subscriber.changed(),
        Some(VehicleReadings {
            daylight: Some(Daylight::Day),
            vitals: VehicleDataState::NothingSent,
            speed_track: None,
        })
    );
}

#[test]
fn the_newest_reading_of_the_vehicle_replaces_the_one_before() {
    let (publisher, mut subscriber) = vehicle_data_flow();
    publisher.publish(SensorValues::NightMode(Daylight::Day));
    assert_eq!(daylight_of(subscriber.changed()), Some(Daylight::Day));

    publisher.publish(SensorValues::NightMode(Daylight::Night));
    assert_eq!(daylight_of(subscriber.changed()), Some(Daylight::Night));
}

#[test]
fn a_failed_night_mode_sensor_hides_its_reading_until_it_works_again() {
    let (publisher, mut subscriber) = vehicle_data_flow();
    publisher.publish(SensorValues::NightMode(Daylight::Night));
    let _first = subscriber.changed();

    publisher.publish_availability(Sensor::NightMode, SensorAvailability::FailedForNow);
    assert_eq!(daylight_of(subscriber.changed()), None);
    publisher.publish_availability(Sensor::NightMode, SensorAvailability::Available);
    assert_eq!(daylight_of(subscriber.changed()), Some(Daylight::Night));
}
