// SPDX-License-Identifier: GPL-3.0-only
use librehup_aap_sensors::Event;
use librehup_vehicle_data::{ParkingBrakeState, Position, Sensor, VehicleData, VehicleDataState};

use super::support::{BATCH, Harness, RESPONSE, bool_field, bytes_field, int32_field};

#[test]
fn responses_pair_with_the_oldest_unanswered_request() {
    let mut harness = Harness::new(&[1, 3, 8]);
    let _requests = harness.open();

    assert_eq!(harness.events(RESPONSE, &[8, 0]), []);
    assert_eq!(
        harness.events(RESPONSE, &[8, 2]),
        [Event::Refused {
            sensor: Some(Sensor::Speed),
            status: Some(2),
        }]
    );
    assert_eq!(
        harness.events(RESPONSE, &[0xff]),
        [Event::Refused {
            sensor: Some(Sensor::Gear),
            status: None,
        }]
    );
    assert_eq!(harness.events(RESPONSE, &[8, 3]), []);

    let mut batch = bytes_field(3, &int32_field(1, 12_500));
    batch.extend(bytes_field(8, &int32_field(1, 100)));
    batch.extend(bytes_field(
        1,
        &[int32_field(2, 100_000_000), int32_field(3, 200_000_000)].concat(),
    ));
    assert_eq!(harness.events(BATCH, &batch), []);
    assert_eq!(
        harness.vehicle_data_changed(),
        Some(VehicleDataState::Latest(VehicleData {
            position: Position::new(10.0, 20.0, None).ok(),
            ..VehicleData::default()
        }))
    );
}

#[test]
fn missing_and_malformed_response_statuses_refuse_only_their_sensor() {
    for body in [&[][..], &[8][..], &[0xff][..]] {
        let mut harness = Harness::new(&[6, 7]);
        let _requests = harness.open();
        assert_eq!(
            harness.events(RESPONSE, body),
            [Event::Refused {
                sensor: Some(Sensor::Fuel),
                status: None,
            }]
        );
        assert_eq!(harness.events(RESPONSE, &[8, 0]), []);

        let mut batch = bytes_field(6, &int32_field(1, 50));
        batch.extend(bytes_field(7, &bool_field(1, true)));
        assert_eq!(harness.events(BATCH, &batch), []);
        assert_eq!(
            harness.vehicle_data_changed(),
            Some(VehicleDataState::Latest(VehicleData {
                parking_brake: Some(ParkingBrakeState::Engaged),
                ..VehicleData::default()
            }))
        );
    }
}

#[test]
fn a_refused_open_disables_only_the_sensor_service() {
    let mut harness = Harness::new(&[1, 3]);
    assert_eq!(
        harness.refused(),
        [Event::Refused {
            sensor: None,
            status: None,
        }]
    );
    let (messages, events) = harness.open();
    assert_eq!(messages, []);
    assert_eq!(events, []);

    let speed = bytes_field(3, &int32_field(1, 12_500));
    assert_eq!(harness.events(BATCH, &speed), []);
    assert_eq!(
        harness.vehicle_data_changed(),
        Some(VehicleDataState::NothingSent)
    );
}

#[test]
fn batches_before_open_are_ignored() {
    let mut harness = Harness::new(&[3]);
    let speed = bytes_field(3, &int32_field(1, 12_500));
    assert_eq!(harness.events(BATCH, &speed), []);
    assert_eq!(
        harness.vehicle_data_changed(),
        Some(VehicleDataState::NothingSent)
    );
}
