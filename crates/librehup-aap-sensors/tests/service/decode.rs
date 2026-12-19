// SPDX-License-Identifier: GPL-3.0-only
use std::num::NonZeroU8;

use librehup_aap_sensors::Event;
use librehup_vehicle_data::{
    Altitude, CruiseControl, CruiseState, Daylight, Distance, FuelLevel, Gear, Heading,
    InvalidValue, ParkingBrakeState, Position, PositionAccuracy, SatelliteCount, Sensor, Speed,
    VehicleData, VehicleDataState, VehicleReadings,
};

use super::support::{BATCH, Harness, batch, bool_field, bytes_field, int32_field, uint32_field};

const fn latest(data: VehicleData) -> VehicleDataState {
    VehicleDataState::Latest(data)
}

#[test]
fn every_supported_batch_type_becomes_vehicle_data() -> Result<(), InvalidValue> {
    let location = [
        int32_field(2, 481_400_000),
        int32_field(3, 115_800_000),
        uint32_field(4, 8_500),
        int32_field(5, 52_345),
        int32_field(6, 12_500),
        int32_field(7, -158_000_000),
    ]
    .concat();
    let speed_data = [
        int32_field(1, 12_500),
        bool_field(2, true),
        int32_field(4, 12_500),
    ]
    .concat();
    let fuel = [int32_field(1, 55), int32_field(2, 420)].concat();
    let body = [
        batch(10, &[bool_field(1, true)]),
        batch(1, &[location]),
        batch(3, &[speed_data]),
        batch(6, &[fuel]),
        batch(7, &[bool_field(1, true)]),
        batch(8, &[int32_field(1, 6)]),
        batch(21, &[[int32_field(1, 11), int32_field(2, 16)].concat()]),
    ]
    .concat();
    let mut harness = Harness::accepted(&[10, 1, 3, 6, 7, 8, 21]);

    assert_eq!(harness.events(BATCH, &body), []);
    assert_eq!(
        harness.readings_changed(),
        Some(VehicleReadings {
            daylight: Some(Daylight::Night),
            vitals: latest(VehicleData {
                position: Some(Position::new(
                    48.14,
                    11.58,
                    Some(PositionAccuracy::new(8.5)?)
                )?),
                altitude: Some(Altitude::new(523.45)?),
                gps_speed: Some(Speed::new(45.0)?),
                heading: Some(Heading::new(-158.0)?),
                speed: Some(Speed::new(45.0)?),
                cruise_control: Some(CruiseControl {
                    state: CruiseState::Holding,
                    set_speed: Some(Speed::new(45.0)?),
                }),
                fuel: Some(FuelLevel::new(55.0)?),
                range: Some(Distance::new(420.0)?),
                parking_brake: Some(ParkingBrakeState::Engaged),
                gear: NonZeroU8::new(6).map(Gear::Forward),
                satellites_in_view: Some(SatelliteCount::new(16)),
                satellites_used_in_fix: Some(SatelliteCount::new(11)),
            }),
            speed_track: None,
        })
    );
    Ok(())
}

#[test]
fn the_last_fully_decodable_values_of_each_type_win() -> Result<(), InvalidValue> {
    let speeds = batch(
        3,
        &[
            int32_field(1, 1_000),
            [int32_field(1, 2_000), bool_field(2, false)].concat(),
            bool_field(2, true),
        ],
    );
    let satellite_counts = batch(
        21,
        &[
            [int32_field(1, 16), int32_field(2, 11)].concat(),
            int32_field(1, 20),
        ],
    );
    let gears = batch(8, &[int32_field(1, 100), int32_field(1, 999)]);
    let body = [speeds, satellite_counts, gears].concat();
    let mut harness = Harness::accepted(&[3, 8, 21]);

    assert_eq!(harness.events(BATCH, &body), []);
    assert_eq!(
        harness.vehicle_data_changed(),
        Some(latest(VehicleData {
            speed: Some(Speed::new(7.2)?),
            cruise_control: Some(CruiseControl {
                state: CruiseState::Off,
                set_speed: None,
            }),
            gear: Some(Gear::Drive),
            satellites_in_view: Some(SatelliteCount::new(16)),
            satellites_used_in_fix: Some(SatelliteCount::new(11)),
            ..VehicleData::default()
        }))
    );
    Ok(())
}

#[test]
fn a_malformed_sensor_list_does_not_hide_other_sensor_lists() -> Result<(), InvalidValue> {
    let mut body = vec![0x0a, 0x01, 0x08];
    body.extend(bytes_field(3, &int32_field(1, 12_500)));
    let mut harness = Harness::accepted(&[1, 3]);

    assert_eq!(
        harness.events(BATCH, &body),
        [Event::Unreadable {
            sensor: Sensor::Location,
        }]
    );
    assert_eq!(
        harness.vehicle_data_changed(),
        Some(latest(VehicleData {
            speed: Some(Speed::new(45.0)?),
            ..VehicleData::default()
        }))
    );
    Ok(())
}

#[test]
fn invalid_or_absent_values_are_not_replaced_with_zero() -> Result<(), InvalidValue> {
    let location = [
        int32_field(2, 100_000_000),
        int32_field(3, 200_000_000),
        int32_field(5, 0),
        int32_field(6, -1),
        int32_field(7, 0),
    ]
    .concat();
    let fuel = [int32_field(1, -1), int32_field(2, 0)].concat();
    let body = [
        batch(1, &[location]),
        batch(3, &[bool_field(2, true)]),
        batch(6, &[fuel]),
        batch(8, &[int32_field(1, 999)]),
        batch(21, &[[int32_field(1, -1), int32_field(2, 16)].concat()]),
    ]
    .concat();
    let mut harness = Harness::accepted(&[1, 3, 6, 8, 21]);

    assert_eq!(harness.events(BATCH, &body), []);
    assert_eq!(
        harness.vehicle_data_changed(),
        Some(latest(VehicleData {
            position: Some(Position::new(10.0, 20.0, None)?),
            altitude: Some(Altitude::new(0.0)?),
            heading: Some(Heading::new(0.0)?),
            range: Some(Distance::new(0.0)?),
            ..VehicleData::default()
        }))
    );

    assert_eq!(harness.events(BATCH, &[]), []);
    assert_eq!(harness.vehicle_data_changed(), None);
    Ok(())
}

#[test]
fn cruise_states_and_satellite_field_order_follow_the_wire_contract() -> Result<(), InvalidValue> {
    let speeds = batch(
        3,
        &[
            [int32_field(1, 0), int32_field(4, 10_000)].concat(),
            [
                int32_field(1, 0),
                bool_field(2, false),
                int32_field(4, 10_000),
            ]
            .concat(),
        ],
    );
    let satellite_counts = batch(21, &[[int32_field(1, 16), int32_field(2, 11)].concat()]);
    let mut harness = Harness::accepted(&[3, 21]);

    assert_eq!(
        harness.events(BATCH, &[speeds, satellite_counts].concat()),
        []
    );
    assert_eq!(
        harness.vehicle_data_changed(),
        Some(latest(VehicleData {
            speed: Some(Speed::new(0.0)?),
            cruise_control: Some(CruiseControl {
                state: CruiseState::Standby,
                set_speed: Some(Speed::new(36.0)?),
            }),
            satellites_in_view: Some(SatelliteCount::new(16)),
            satellites_used_in_fix: Some(SatelliteCount::new(11)),
            ..VehicleData::default()
        }))
    );
    Ok(())
}
