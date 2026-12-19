// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_aosp_wireless::{AudioProfile, ProfileState};
use librehup_usb_transport::{UsbCable, VehicleApproval};
use librehup_vehicle_memory::{BluetoothAddress, PairedVehicle, RememberedVehicle, VehicleName};
use librehup_wireless_transport::FailureReason;
use librehup_wireless_wait::{
    Audio, Hold, Link, PathResult, StopMode, WaitAction, WaitInput, WaitShown, WirelessPath,
};

use super::{BootInstant, VehicleWaitState};

fn boot(seconds: u64) -> BootInstant {
    BootInstant::from_boot_duration(std::time::Duration::from_secs(seconds))
}

fn vehicle(name: &str, last_octet: &str) -> PairedVehicle {
    let address = match BluetoothAddress::new(["00:1E:B2:4C:7A:", last_octet].concat()) {
        Ok(address) => address,
        Err(error) => panic!("invalid test address: {error}"),
    };
    PairedVehicle {
        name: VehicleName::new(name.to_owned()),
        address,
    }
}

fn apply(state: &mut VehicleWaitState, input: WaitInput) -> Vec<WaitAction> {
    let Some(wait) = state.wait_mut() else {
        panic!("expected an initialized VehicleWait");
    };
    wait.apply(input)
}

#[test]
fn first_connect_tap_inherits_known_link_and_audio_state_and_keeps_listen_open() {
    let mut state = VehicleWaitState::default();
    let wagon = vehicle("Wagon", "01");

    assert_eq!(
        state.record_audio(
            &wagon.address,
            AudioProfile::HandsFree,
            ProfileState::Connected,
            None,
        ),
        Audio::Settled
    );
    let input = state.prepare_connect_tap(wagon.clone());
    assert_eq!(
        apply(&mut state, input),
        [
            WaitAction::Start(WirelessPath::Listen),
            WaitAction::Start(WirelessPath::Dial),
        ]
    );
    assert_eq!(
        apply(
            &mut state,
            WaitInput::PathEnded {
                path: WirelessPath::Dial,
                result: PathResult::Failed(FailureReason::ConnectionFailed),
            },
        ),
        []
    );
    assert_eq!(
        state.take_wait_shown(),
        Some((
            wagon,
            Some(WaitShown::ListeningAfterFailure {
                reason: FailureReason::ConnectionFailed,
                stage: None,
            }),
        ))
    );
}

#[test]
fn switching_vehicle_on_connect_tap_preserves_known_link_and_changing_audio() {
    let mut state = VehicleWaitState::default();
    let first = vehicle("First", "01");
    let second = vehicle("Second", "02");

    let first_tap = state.prepare_connect_tap(first);
    assert_eq!(
        apply(&mut state, first_tap),
        [
            WaitAction::Start(WirelessPath::Listen),
            WaitAction::Start(WirelessPath::Dial),
        ]
    );

    state.record_link(second.address.clone(), Link::Up, None);
    assert_eq!(
        state.record_audio(
            &second.address,
            AudioProfile::HandsFree,
            ProfileState::Connecting,
            None,
        ),
        Audio::Changing
    );

    let switch_tap = state.prepare_connect_tap(second.clone());
    assert_eq!(
        apply(&mut state, switch_tap),
        [
            WaitAction::Stop {
                path: WirelessPath::Listen,
                mode: StopMode::Normal,
            },
            WaitAction::Stop {
                path: WirelessPath::Dial,
                mode: StopMode::Normal,
            },
        ]
    );
    assert_eq!(
        apply(
            &mut state,
            WaitInput::PathEnded {
                path: WirelessPath::Listen,
                result: PathResult::Stopped,
            },
        ),
        [WaitAction::Start(WirelessPath::Listen)]
    );
    assert_eq!(
        apply(
            &mut state,
            WaitInput::PathEnded {
                path: WirelessPath::Dial,
                result: PathResult::Stopped,
            },
        ),
        [WaitAction::Held {
            path: WirelessPath::Dial,
            hold: Hold::AudioChanging,
        }]
    );

    assert_eq!(
        state.record_audio(
            &second.address,
            AudioProfile::HandsFree,
            ProfileState::Connected,
            None,
        ),
        Audio::Settled
    );
    assert_eq!(
        apply(
            &mut state,
            WaitInput::Audio {
                vehicle: second.address.clone(),
                audio: Audio::Settled,
            },
        ),
        [WaitAction::Start(WirelessPath::Dial)]
    );
    assert_eq!(
        apply(
            &mut state,
            WaitInput::PathEnded {
                path: WirelessPath::Dial,
                result: PathResult::Failed(FailureReason::ConnectionFailed),
            },
        ),
        []
    );
    assert_eq!(
        state.take_wait_shown(),
        Some((
            second,
            Some(WaitShown::ListeningAfterFailure {
                reason: FailureReason::ConnectionFailed,
                stage: None,
            }),
        ))
    );
}

#[test]
fn retry_connect_tap_republishes_an_identical_listening_after_failure() {
    let mut state = VehicleWaitState::default();
    let wagon = vehicle("Wagon", "01");
    state.record_link(wagon.address.clone(), Link::Working, None);

    let first_tap = state.prepare_connect_tap(wagon.clone());
    assert_eq!(
        apply(&mut state, first_tap),
        [
            WaitAction::Start(WirelessPath::Listen),
            WaitAction::Start(WirelessPath::Dial),
        ]
    );
    assert_eq!(
        apply(
            &mut state,
            WaitInput::PathEnded {
                path: WirelessPath::Dial,
                result: PathResult::Failed(FailureReason::ConnectionFailed),
            },
        ),
        []
    );
    let expected = Some((
        wagon.clone(),
        Some(WaitShown::ListeningAfterFailure {
            reason: FailureReason::ConnectionFailed,
            stage: None,
        }),
    ));
    assert_eq!(state.take_wait_shown(), expected);
    assert_eq!(state.take_wait_shown(), None);

    let retry_tap = state.prepare_connect_tap(wagon);
    assert_eq!(
        apply(&mut state, retry_tap),
        [WaitAction::Start(WirelessPath::Dial)]
    );
    assert_eq!(
        apply(
            &mut state,
            WaitInput::PathEnded {
                path: WirelessPath::Dial,
                result: PathResult::Failed(FailureReason::ConnectionFailed),
            },
        ),
        []
    );
    assert_eq!(state.take_wait_shown(), expected);
}

#[test]
fn bluetooth_off_clears_recorded_link_and_audio_state() {
    let mut state = VehicleWaitState::default();
    let wagon = vehicle("Wagon", "01");
    state.record_link(wagon.address.clone(), Link::Working, None);
    assert_eq!(
        state.record_audio(
            &wagon.address,
            AudioProfile::Media,
            ProfileState::Connecting,
            None,
        ),
        Audio::Changing
    );

    state.record_bluetooth_off();

    let surroundings = state.surroundings_for(&wagon.address);
    assert_eq!(surroundings.link, Link::Unknown);
    assert_eq!(surroundings.audio, Audio::Settled);
}

#[test]
fn seeded_remembered_vehicle_inherits_known_link_usb_and_link_down_clears_only_its_audio() {
    let mut state = VehicleWaitState::default();
    let wagon = vehicle("Wagon", "01");
    let sedan = vehicle("Sedan", "02");
    state.set_usb(UsbCable::Vehicle(VehicleApproval::Needed));
    state.record_link(wagon.address.clone(), Link::Working, None);
    assert_eq!(
        state.record_audio(
            &wagon.address,
            AudioProfile::HandsFree,
            ProfileState::Connecting,
            None,
        ),
        Audio::Changing
    );
    assert_eq!(
        state.record_audio(
            &sedan.address,
            AudioProfile::HandsFree,
            ProfileState::Connecting,
            None,
        ),
        Audio::Changing
    );

    state.seed_remembered(RememberedVehicle::new(wagon.clone()));
    assert_eq!(
        state.wait().map(|wait| wait.memory().vehicle()),
        Some(&wagon)
    );
    assert_eq!(
        apply(&mut state, WaitInput::WifiOn),
        [
            WaitAction::Start(WirelessPath::Listen),
            WaitAction::Held {
                path: WirelessPath::Dial,
                hold: Hold::UsbAttached,
            },
        ]
    );

    state.record_link_down(&wagon.address, None);
    let wagon_after = state.surroundings_for(&wagon.address);
    assert_eq!(wagon_after.link, Link::Down);
    assert_eq!(wagon_after.audio, Audio::Settled);
    assert_eq!(
        state.surroundings_for(&sedan.address).audio,
        Audio::Changing
    );
}

#[test]
fn first_connect_tap_inherits_changing_audio_and_holds_dial_until_settled() {
    let mut state = VehicleWaitState::default();
    let wagon = vehicle("Wagon", "01");
    state.record_link(wagon.address.clone(), Link::Up, None);
    assert_eq!(
        state.record_audio(
            &wagon.address,
            AudioProfile::HandsFree,
            ProfileState::Connecting,
            None,
        ),
        Audio::Changing
    );

    let input = state.prepare_connect_tap(wagon.clone());
    assert_eq!(
        apply(&mut state, input),
        [
            WaitAction::Start(WirelessPath::Listen),
            WaitAction::Held {
                path: WirelessPath::Dial,
                hold: Hold::AudioChanging,
            },
        ]
    );

    assert_eq!(
        state.record_audio(
            &wagon.address,
            AudioProfile::HandsFree,
            ProfileState::Connected,
            None,
        ),
        Audio::Settled
    );
    assert_eq!(
        apply(
            &mut state,
            WaitInput::Audio {
                vehicle: wagon.address,
                audio: Audio::Settled,
            },
        ),
        [WaitAction::Start(WirelessPath::Dial)]
    );
}

#[test]
fn live_status_tracks_radios_unknown_bt_devices_and_out_of_range() {
    use std::time::Duration;

    use librehup_wireless_wait::{IdleReason, RadioState, VehiclePresence, WifiStatus};

    let mut state = VehicleWaitState::default();
    let t0 = boot(1_000);
    let other = vehicle("Headphones", "99");
    let wagon = vehicle("Wagon", "01");

    state.record_bluetooth_on();
    state.record_wifi_on();
    state.record_link(other.address.clone(), Link::Working, Some(t0));
    let no_vehicle = state.live_status_at(Some(t0));
    assert_eq!(no_vehicle.bluetooth, RadioState::On);
    assert_eq!(no_vehicle.wifi, WifiStatus::On);
    assert_eq!(
        no_vehicle.vehicle,
        VehiclePresence::NoneRememberedOtherConnected
    );
    assert_eq!(no_vehicle.reason, IdleReason::NoRememberedVehicle);
    assert_eq!(state.next_refresh_delay(t0), None);

    state.record_link(wagon.address.clone(), Link::Up, Some(t0));
    state.record_link_down(&wagon.address, Some(t0 + Duration::from_secs(10)));
    state.seed_remembered(RememberedVehicle::new(wagon));
    let out_of_range = state.live_status_at(Some(t0 + Duration::from_secs(20)));
    assert_eq!(
        out_of_range.reason,
        IdleReason::VehicleOutOfRange {
            since: Some(Duration::from_secs(10)),
        }
    );
    assert_eq!(
        state.next_refresh_delay(t0 + Duration::from_secs(20)),
        Some(Duration::from_secs(1))
    );
    assert_eq!(
        state.next_refresh_delay(t0 + Duration::from_secs(75)),
        Some(Duration::from_secs(55))
    );
}

#[test]
fn live_status_tracks_reconnect_after_drop_audio_profiles_and_wifi_off() {
    use std::time::Duration;

    use librehup_wireless_wait::{ConnectedAudioProfiles, IdleReason, VehiclePresence, WifiStatus};

    let mut state = VehicleWaitState::default();
    let t0 = boot(1_000);
    let wagon = vehicle("Wagon", "01");

    state.record_bluetooth_on();
    state.record_wifi_on();
    state.record_link(wagon.address.clone(), Link::Up, Some(t0));
    state.record_link_down(&wagon.address, Some(t0 + Duration::from_secs(10)));
    state.seed_remembered(RememberedVehicle::new(wagon.clone()));

    let reconnected_at = t0 + Duration::from_secs(48);
    state.record_link(wagon.address.clone(), Link::Up, Some(reconnected_at));
    assert_eq!(
        apply(
            &mut state,
            WaitInput::Link {
                vehicle: wagon.address.clone(),
                link: Link::Up,
            },
        ),
        [
            WaitAction::Remember(librehup_vehicle_memory::TripEvent::LinkUp),
            WaitAction::Start(WirelessPath::Listen),
            WaitAction::Held {
                path: WirelessPath::Dial,
                hold: Hold::LinkNotEncrypted,
            },
        ]
    );
    assert_eq!(
        state.record_audio(
            &wagon.address,
            AudioProfile::HandsFree,
            ProfileState::Connected,
            Some(reconnected_at + Duration::from_secs(1)),
        ),
        Audio::Settled
    );
    assert_eq!(
        state.record_audio(
            &wagon.address,
            AudioProfile::Media,
            ProfileState::Connected,
            Some(reconnected_at + Duration::from_secs(2)),
        ),
        Audio::Settled
    );
    assert_eq!(
        apply(
            &mut state,
            WaitInput::Link {
                vehicle: wagon.address.clone(),
                link: Link::Working,
            },
        ),
        [WaitAction::Start(WirelessPath::Dial)]
    );

    let check_at = reconnected_at + Duration::from_secs(12);
    let status = state
        .take_live_status_at(Some(check_at))
        .unwrap_or_else(|| panic!("expected initial live status publish"));
    assert_eq!(state.take_live_status_at(Some(check_at)), None);
    assert!(
        state
            .take_live_status_at(Some(check_at + Duration::from_secs(1)))
            .is_some()
    );

    match status.vehicle {
        VehiclePresence::Remembered(remembered) => {
            assert_eq!(remembered.vehicle, wagon);
            assert_eq!(remembered.link, Link::Working);
            assert_eq!(remembered.link_age, Some(Duration::from_secs(12)));
            assert_eq!(
                remembered.reconnected_after_drop,
                Some(Duration::from_secs(38))
            );
            assert_eq!(
                remembered.audio_profiles,
                ConnectedAudioProfiles {
                    hands_free: true,
                    media: true,
                }
            );
            assert!(remembered.listen_active);
        }
        other => panic!("expected Remembered vehicle presence, got {other:?}"),
    }

    state.record_wifi_off();
    let wifi_off = state.live_status_at(Some(check_at));
    assert_eq!(wifi_off.wifi, WifiStatus::Off);
    assert_eq!(wifi_off.reason, IdleReason::WifiOff);
}

#[test]
fn due_live_status_refreshes_immediately_when_a_message_crosses_a_second_or_minute_boundary() {
    use std::time::Duration;

    use librehup_wireless_wait::IdleReason;

    let mut state = VehicleWaitState::default();
    let wagon = vehicle("Wagon", "01");
    let down_at = boot(1_000);
    state.record_bluetooth_on();
    state.record_wifi_on();
    state.record_link(wagon.address.clone(), Link::Up, Some(boot(990)));
    state.record_link_down(&wagon.address, Some(down_at));
    state.seed_remembered(RememberedVehicle::new(wagon));

    let at_20s = down_at + Duration::from_secs(20);
    let published_20s = state
        .take_live_status_at(Some(at_20s))
        .unwrap_or_else(|| panic!("expected initial 20s publish"));
    assert_eq!(
        published_20s.reason,
        IdleReason::VehicleOutOfRange {
            since: Some(Duration::from_secs(20)),
        }
    );
    assert_eq!(
        state.take_due_live_status_at(Some(at_20s + Duration::from_millis(500))),
        None
    );

    let crossed_second = down_at + Duration::from_secs(21) + Duration::from_millis(50);
    assert_eq!(
        state.next_refresh_delay(crossed_second),
        Some(Duration::ZERO)
    );
    let refreshed_21s = state
        .take_due_live_status_at(Some(crossed_second))
        .unwrap_or_else(|| panic!("expected immediate refresh after crossing 1s boundary"));
    assert_eq!(
        refreshed_21s.reason,
        IdleReason::VehicleOutOfRange {
            since: Some(Duration::from_secs(21)),
        }
    );
    assert_eq!(
        state.next_refresh_delay(crossed_second),
        Some(Duration::from_millis(950))
    );

    let at_1m = down_at + Duration::from_secs(60);
    let published_1m = state
        .take_live_status_at(Some(at_1m))
        .unwrap_or_else(|| panic!("expected 1m publish"));
    assert_eq!(
        published_1m.reason,
        IdleReason::VehicleOutOfRange {
            since: Some(Duration::from_secs(60)),
        }
    );
    assert_eq!(
        state.next_refresh_delay(at_1m),
        Some(Duration::from_secs(60))
    );

    let crossed_minute = down_at + Duration::from_secs(120) + Duration::from_millis(50);
    assert_eq!(
        state.next_refresh_delay(crossed_minute),
        Some(Duration::ZERO)
    );
    let refreshed_2m = state
        .take_due_live_status_at(Some(crossed_minute))
        .unwrap_or_else(|| panic!("expected immediate refresh after crossing 1m boundary"));
    assert_eq!(
        refreshed_2m.reason,
        IdleReason::VehicleOutOfRange {
            since: Some(Duration::from_secs(120)),
        }
    );
    assert_eq!(
        state.next_refresh_delay(crossed_minute),
        Some(Duration::from_millis(59_950))
    );
}

#[test]
fn stopped_age_uses_recorded_monotonic_stop_time_and_never_fabricates_startup() {
    use std::time::Duration;

    use librehup_vehicle_memory::TripEvent;
    use librehup_wireless_wait::IdleReason;

    let wagon = vehicle("Wagon", "01");
    let t0 = boot(1_000);

    let mut unrecorded = VehicleWaitState::default();
    unrecorded.record_bluetooth_on();
    unrecorded.record_wifi_on();
    unrecorded.record_link(wagon.address.clone(), Link::Working, Some(t0));
    unrecorded
        .seed_remembered(RememberedVehicle::new(wagon.clone()).after(TripEvent::StoppedByUser));
    assert_eq!(
        unrecorded.live_status_at(Some(t0)).reason,
        IdleReason::StoppedByUser { since: None }
    );
    assert_eq!(
        unrecorded
            .live_status_at(Some(t0 + Duration::from_secs(49)))
            .reason,
        IdleReason::StoppedByUser { since: None }
    );

    let mut live = VehicleWaitState::default();
    live.record_bluetooth_on();
    live.record_wifi_on();
    live.record_link(wagon.address.clone(), Link::Working, Some(t0));
    live.seed_remembered(RememberedVehicle::new(wagon).after(TripEvent::StoppedByUser));
    live.record_stopped_at(Some(t0 + Duration::from_secs(10)));
    assert_eq!(
        live.live_status_at(Some(t0 + Duration::from_secs(35)))
            .reason,
        IdleReason::StoppedByUser {
            since: Some(Duration::from_secs(25)),
        }
    );
    assert_eq!(
        live.next_refresh_delay(t0 + Duration::from_secs(35)),
        Some(Duration::from_secs(1))
    );
}

#[test]
fn single_start_refusal_records_timestamp_without_scheduling_refusal_refresh_until_shown() {
    use std::time::Duration;

    use librehup_wireless_transport::WirelessStage;
    use librehup_wireless_wait::IdleReason;

    let mut state = VehicleWaitState::default();
    let wagon = vehicle("Wagon", "01");
    let t0 = boot(1_000);
    state.record_bluetooth_on();
    state.record_wifi_on();
    state.record_link(wagon.address.clone(), Link::Working, None);
    state.seed_remembered(RememberedVehicle::new(wagon));

    assert_eq!(
        apply(&mut state, WaitInput::WifiOn),
        [
            WaitAction::Start(WirelessPath::Listen),
            WaitAction::Start(WirelessPath::Dial),
        ]
    );
    assert_eq!(
        apply(
            &mut state,
            WaitInput::Stage {
                path: WirelessPath::Dial,
                stage: WirelessStage::VehicleWifiStart,
            },
        ),
        []
    );
    assert_eq!(
        apply(&mut state, WaitInput::WifiStartRefused(WirelessPath::Dial)),
        []
    );

    let after_first = state.live_status_at(Some(t0));
    assert_eq!(
        after_first.reason,
        IdleReason::Connecting(WirelessStage::VehicleWifiStart)
    );
    assert_eq!(state.next_refresh_delay(t0), None);

    assert_eq!(
        apply(&mut state, WaitInput::WifiStartRefused(WirelessPath::Dial)),
        []
    );
    let t1 = t0 + Duration::from_secs(5);
    let after_second = state.live_status_at(Some(t1));
    assert_eq!(
        after_second.reason,
        IdleReason::VehicleRefusingStart {
            count: 2,
            since: Some(Duration::from_secs(5)),
        }
    );
    assert_eq!(state.next_refresh_delay(t1), Some(Duration::from_secs(1)));
}
