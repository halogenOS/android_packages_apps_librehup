// SPDX-License-Identifier: GPL-3.0-only
use librehup_aap_sensors::Event;
use librehup_vehicle_data::{Gear, Sensor, VehicleData, VehicleDataState};

use super::support::{BATCH, ERROR, Harness, RESPONSE, batch, int32_field};

fn sensor_error(sensor: i32, error: i32) -> Vec<u8> {
    [int32_field(1, sensor), int32_field(2, error)].concat()
}

#[test]
fn a_failed_sensor_hides_its_values_until_it_reports_that_it_works() {
    let mut harness = Harness::accepted(&[8]);
    assert_eq!(harness.events(BATCH, &batch(8, &[int32_field(1, 100)])), []);
    let driving = Some(VehicleDataState::Latest(VehicleData {
        gear: Some(Gear::Drive),
        ..VehicleData::default()
    }));
    let hidden = Some(VehicleDataState::Latest(VehicleData::default()));
    assert_eq!(harness.vehicle_data_changed(), driving);

    for (error, shown) in [(2, &hidden), (1, &driving), (3, &hidden), (1, &driving)] {
        assert_eq!(harness.events(ERROR, &sensor_error(8, error)), []);
        assert_eq!(&harness.vehicle_data_changed(), shown);
    }
}

#[test]
fn unknown_error_types_mark_only_the_named_sensor_unreadable() {
    let mut harness = Harness::accepted(&[1, 3]);
    assert_eq!(
        harness.events(ERROR, &sensor_error(1, 9)),
        [Event::Unreadable {
            sensor: Sensor::Location,
        }]
    );
}

#[test]
fn errors_for_unrequested_refused_and_unknown_sensors_are_ignored() {
    let mut harness = Harness::new(&[1, 3]);
    let _requests = harness.open();
    assert_eq!(harness.events(RESPONSE, &[8, 0]), []);
    assert_eq!(
        harness.events(RESPONSE, &[8, 3]),
        [Event::Refused {
            sensor: Some(Sensor::Speed),
            status: Some(3),
        }]
    );

    for sensor in [2, 3, 6] {
        assert_eq!(harness.events(ERROR, &sensor_error(sensor, 3)), []);
        assert_eq!(harness.events(ERROR, &sensor_error(sensor, 99)), []);
    }
    assert_eq!(harness.events(ERROR, &[0xff]), []);
    assert_eq!(harness.events(0x8005, &sensor_error(1, 3)), []);
}
