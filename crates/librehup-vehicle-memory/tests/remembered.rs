// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_aap_bootstrap::{AccessPoint, Frequency, SecurityMode};
use librehup_vehicle_memory::{
    BluetoothAddress, DecodeError, PairedVehicle, PersonAct, ProjectionAddress, RememberedVehicle,
    Trip, TripEvent, VehicleName, VehicleNetwork,
};

fn vehicle(address: &str) -> PairedVehicle {
    let Ok(address) = BluetoothAddress::new(address) else {
        panic!("the test address is invalid");
    };
    PairedVehicle {
        name: VehicleName::new("Sample vehicle".to_owned()),
        address,
    }
}

fn network() -> VehicleNetwork {
    let Some(access_point) = AccessPoint::new(
        "test-ap".to_owned(),
        "fixture-key".to_owned(),
        Some("02:00:00:00:00:01".to_owned()),
        SecurityMode::WpaWpa2Personal,
    ) else {
        panic!("the test access point is invalid");
    };
    let Ok(endpoint) = ProjectionAddress::new("192.0.2.1", 5288) else {
        panic!("the test endpoint is invalid");
    };
    VehicleNetwork::new(access_point, endpoint, Some(Frequency::new(5180)))
}

fn remembered() -> RememberedVehicle {
    RememberedVehicle::connected(vehicle("00:1E:B2:4C:7A:19"), network(), None)
}

fn after(vehicle: &RememberedVehicle, events: &[TripEvent]) -> RememberedVehicle {
    events
        .iter()
        .fold(vehicle.clone(), |vehicle, event| vehicle.after(*event))
}

fn encoded(vehicle: &RememberedVehicle) -> String {
    match vehicle.encode() {
        Ok(text) => text,
        Err(error) => panic!("the remembered vehicle cannot be encoded: {error}"),
    }
}

#[test]
fn three_links_in_a_row_that_carry_nothing_make_the_dial_give_way() {
    let short = [TripEvent::LinkUp, TripEvent::LinkDown];
    let twice = after(&remembered(), &[short, short].concat());
    let thrice = after(&twice, &short);

    assert_eq!(twice.short_links().in_a_row(), 2);
    assert!(!twice.short_links().dial_gives_way());
    assert_eq!(thrice.short_links().in_a_row(), 3);
    assert!(thrice.short_links().dial_gives_way());
}

#[test]
fn a_link_that_carries_a_projection_resets_the_short_links() {
    let short = [TripEvent::LinkUp, TripEvent::LinkDown];
    let carried = after(
        &remembered(),
        &[
            &short[..],
            &short[..],
            &[
                TripEvent::LinkUp,
                TripEvent::LinkCarried,
                TripEvent::LinkDown,
            ][..],
        ]
        .concat(),
    );

    assert_eq!(carried.short_links().in_a_row(), 0);
}

#[test]
fn a_link_down_without_a_link_up_counts_no_short_link() {
    let down = after(&remembered(), &[TripEvent::LinkDown, TripEvent::LinkDown]);

    assert_eq!(down.short_links().in_a_row(), 0);
}

#[test]
fn the_link_down_of_the_vehicle_ends_every_pause_and_stop_of_the_trip() {
    let paused = after(
        &remembered(),
        &[
            TripEvent::EndedOnVehicle,
            TripEvent::NeedsPerson,
            TripEvent::StoppedByUser,
        ],
    );
    assert!(paused.trip().dials_paused());
    assert!(paused.trip().stopped_by_user());

    assert_eq!(paused.after(TripEvent::LinkDown).trip(), Trip::default());
}

#[test]
fn a_connect_tap_ends_every_pause_and_stop_of_the_trip() {
    let paused = after(
        &remembered(),
        &[
            TripEvent::EndedOnVehicle,
            TripEvent::NeedsPerson,
            TripEvent::StoppedByUser,
        ],
    );

    assert_eq!(
        paused
            .after(TripEvent::PersonActed(PersonAct::ConnectTap))
            .trip(),
        Trip::default()
    );
}

#[test]
fn an_opened_app_or_an_attached_cable_ends_only_the_stop() {
    for act in [PersonAct::AppOpened, PersonAct::UsbAttached] {
        let paused = after(
            &remembered(),
            &[
                TripEvent::EndedOnVehicle,
                TripEvent::NeedsPerson,
                TripEvent::StoppedByUser,
            ],
        );
        let trip = paused.after(TripEvent::PersonActed(act)).trip();

        assert!(!trip.stopped_by_user());
        assert!(trip.ended_on_vehicle());
        assert!(trip.needs_person());
    }
}

#[test]
fn a_projection_ended_on_the_vehicle_pauses_dials_while_the_link_stays_up() {
    let ended = after(
        &remembered(),
        &[TripEvent::LinkUp, TripEvent::EndedOnVehicle],
    );

    assert!(ended.trip().dials_paused());
    assert!(!ended.trip().needs_person());
    assert!(!ended.trip().stopped_by_user());
}

#[test]
fn a_new_setup_of_the_same_vehicle_keeps_its_short_links_and_ends_its_trip() {
    let short = [TripEvent::LinkUp, TripEvent::LinkDown];
    let before = after(
        &remembered(),
        &[&short[..], &short[..], &[TripEvent::NeedsPerson][..]].concat(),
    );
    let same = RememberedVehicle::connected(vehicle("00:1E:B2:4C:7A:19"), network(), Some(&before));
    let other =
        RememberedVehicle::connected(vehicle("00:1E:B2:4C:7A:20"), network(), Some(&before));

    assert_eq!(same.short_links().in_a_row(), 2);
    assert_eq!(same.trip(), Trip::default());
    assert_eq!(other.short_links().in_a_row(), 0);
    assert_eq!(same.network(), Some(&network()));
}

#[test]
fn a_remembered_vehicle_reads_back_as_it_was_written() {
    let vehicle = after(
        &remembered(),
        &[TripEvent::LinkUp, TripEvent::EndedOnVehicle],
    );

    let decoded = RememberedVehicle::decode(&encoded(&vehicle));

    assert!(matches!(
        decoded,
        Ok(decoded) if decoded.vehicle == vehicle && !decoded.network_unreadable
    ));
}

#[test]
fn a_vehicle_without_a_network_reads_back_without_one() {
    let vehicle = RememberedVehicle::new(vehicle("00:1E:B2:4C:7A:19"));

    let decoded = RememberedVehicle::decode(&encoded(&vehicle));

    assert!(matches!(
        decoded,
        Ok(decoded) if decoded.vehicle == vehicle && !decoded.network_unreadable
    ));
}

#[test]
fn a_network_that_breaks_its_rules_leaves_the_vehicle_remembered_without_it() {
    let text = encoded(&remembered()).replace("192.0.2.1", "127.0.0.1");

    let decoded = RememberedVehicle::decode(&text);

    assert!(matches!(
        decoded,
        Ok(decoded) if decoded.vehicle.network().is_none()
            && decoded.network_unreadable
            && decoded.vehicle.vehicle() == remembered().vehicle()
    ));
}

#[test]
fn an_unreadable_record_names_no_part_of_its_text() {
    let text = encoded(&remembered()).replace("address = ", "address == ");

    let Err(error) = RememberedVehicle::decode(&text) else {
        panic!("a broken record was read");
    };

    assert_eq!(error, DecodeError::Unreadable);
    let shown = format!("{error} {error:?}");
    for private in ["fixture-key", "test-ap", "02:00:00:00:00:01"] {
        assert!(!shown.contains(private));
    }
}

#[test]
fn a_record_with_an_invalid_vehicle_address_is_refused() {
    let text = encoded(&remembered()).replace("00:1E:B2:4C:7A:19", "00:1E");

    assert_eq!(
        RememberedVehicle::decode(&text).map(|decoded| decoded.vehicle),
        Err(DecodeError::Address)
    );
}

#[test]
fn requires_bluetooth_bootstrap_persists_defaults_to_false_and_resets_for_another_vehicle() {
    let unflagged_toml = encoded(&remembered());
    assert!(!unflagged_toml.contains("requires_bluetooth_bootstrap"));
    let decoded_unflagged = RememberedVehicle::decode(&unflagged_toml);
    assert!(matches!(
        decoded_unflagged,
        Ok(decoded) if !decoded.vehicle.requires_bluetooth_bootstrap()
    ));

    let flagged = remembered().requiring_bluetooth_bootstrap(true);
    let flagged_toml = encoded(&flagged);
    assert!(flagged_toml.contains("requires_bluetooth_bootstrap = true"));
    let decoded = RememberedVehicle::decode(&flagged_toml);
    assert!(matches!(
        decoded,
        Ok(decoded) if decoded.vehicle.requires_bluetooth_bootstrap()
    ));

    let same =
        RememberedVehicle::connected(vehicle("00:1E:B2:4C:7A:19"), network(), Some(&flagged));
    assert!(same.requires_bluetooth_bootstrap());

    let other =
        RememberedVehicle::connected(vehicle("00:1E:B2:4C:7A:20"), network(), Some(&flagged));
    assert!(!other.requires_bluetooth_bootstrap());
}

#[test]
fn remembered_wifi_refusals_persists_omits_zero_and_resets_when_cleared_or_switched() {
    let initial = remembered();
    let initial_toml = encoded(&initial);
    assert!(!initial_toml.contains("remembered_wifi_refusals"));
    assert_eq!(initial.remembered_wifi_refusals(), 0);

    let refused_once = initial.with_remembered_wifi_refusals(1);
    let refused_toml = encoded(&refused_once);
    assert!(refused_toml.contains("remembered_wifi_refusals = 1"));
    let decoded = RememberedVehicle::decode(&refused_toml);
    assert!(matches!(
        decoded,
        Ok(decoded) if decoded.vehicle.remembered_wifi_refusals() == 1
    ));

    let same =
        RememberedVehicle::connected(vehicle("00:1E:B2:4C:7A:19"), network(), Some(&refused_once));
    assert_eq!(same.remembered_wifi_refusals(), 1);

    let cleared = same.requiring_bluetooth_bootstrap(false);
    assert_eq!(cleared.remembered_wifi_refusals(), 0);

    let other =
        RememberedVehicle::connected(vehicle("00:1E:B2:4C:7A:20"), network(), Some(&refused_once));
    assert_eq!(other.remembered_wifi_refusals(), 0);
}

#[test]
fn unknown_fields_from_future_builds_are_ignored_on_decode() {
    let base = encoded(&remembered());
    let with_future_fields = format!("future_flag = true\n{base}\nfuture_network_extra = 42\n")
        .replace("[trip]\n", "[trip]\nfuture_trip_flag = true\n");

    let decoded = RememberedVehicle::decode(&with_future_fields);

    assert!(matches!(
        decoded,
        Ok(decoded) if decoded.vehicle == remembered() && !decoded.network_unreadable
    ));
}

#[test]
fn stopped_by_user_pauses_dials() {
    let stopped = after(&remembered(), &[TripEvent::StoppedByUser]);
    assert!(stopped.trip().stopped_by_user());
    assert!(stopped.trip().dials_paused());
}

#[test]
fn stopped_by_user_is_not_persisted_and_legacy_stopped_records_decode_unstopped() {
    let stopped = after(
        &remembered(),
        &[TripEvent::EndedOnVehicle, TripEvent::StoppedByUser],
    );
    assert!(stopped.trip().stopped_by_user());

    let toml_text = encoded(&stopped);
    assert!(!toml_text.contains("stopped_by_user"));
    assert!(!toml_text.contains("stopped_at_epoch_secs"));

    let decoded = RememberedVehicle::decode(&toml_text);
    assert!(matches!(
        decoded,
        Ok(decoded) if !decoded.vehicle.trip().stopped_by_user()
            && decoded.vehicle.trip().ended_on_vehicle()
            && !decoded.network_unreadable
    ));

    let legacy_toml = toml_text.replace(
        "[trip]\n",
        "[trip]\nstopped_by_user = true\nstopped_at_epoch_secs = 1765785000\n",
    );
    let legacy_decoded = RememberedVehicle::decode(&legacy_toml);
    assert!(matches!(
        legacy_decoded,
        Ok(decoded) if !decoded.vehicle.trip().stopped_by_user()
            && decoded.vehicle.trip().ended_on_vehicle()
            && !decoded.network_unreadable
    ));
}
