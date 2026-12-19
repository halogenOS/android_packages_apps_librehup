// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_vehicle_memory::{BluetoothAddress, ProjectionAddress, VehicleName};

#[test]
fn a_blank_vehicle_name_is_refused() {
    assert!(VehicleName::new(" \t".to_owned()).is_none());
    assert!(VehicleName::new(String::new()).is_none());
    assert!(VehicleName::new("Sample vehicle".to_owned()).is_some());
}

#[test]
fn a_logged_vehicle_address_shows_only_its_last_two_bytes() {
    let Ok(address) = BluetoothAddress::new("00:1E:B2:4C:7A:19") else {
        panic!("the test address is invalid");
    };

    assert_eq!(address.masked().to_string(), "XX:XX:XX:XX:7A:19");
}

#[test]
fn rejects_unusable_projection_endpoints_and_malformed_vehicle_addresses() {
    for address in [
        "not-an-address",
        "0.0.0.0",
        "127.0.0.1",
        "224.0.0.1",
        "::",
        "::1",
        "ff02::1",
    ] {
        assert!(ProjectionAddress::new(address, 5288).is_err(), "{address}");
    }
    assert!(ProjectionAddress::new("192.0.2.1", 0).is_err());
    for address in ["020000000001", "02:00:00:00:00", "gg:00:00:00:00:01"] {
        assert!(BluetoothAddress::new(address).is_err(), "{address}");
    }
}
