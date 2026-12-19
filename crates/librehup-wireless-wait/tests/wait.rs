// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_usb_transport::{UsbCable, VehicleApproval};
use librehup_vehicle_memory::{
    BluetoothAddress, PairedVehicle, PersonAct, ProjectionAddress, RememberedVehicle, TripEvent,
    VehicleName, VehicleNetwork,
};
use librehup_wireless_transport::{AccessPoint, FailureReason, SecurityMode, WirelessStage};
use librehup_wireless_wait::{
    Audio, AudioProfile, ConnectedAudioProfiles, Hold, Link, PathResult, ProjectionEnd, StopMode,
    Surroundings, VehicleWait, WaitAction, WaitEnd, WaitInput, WaitRefusal, WaitShown,
    WirelessPath,
};

const LISTEN: WirelessPath = WirelessPath::Listen;
const REMEMBERED: WirelessPath = WirelessPath::RememberedWifi;
const DIAL: WirelessPath = WirelessPath::Dial;

fn address(text: &str) -> BluetoothAddress {
    match BluetoothAddress::new(text) {
        Ok(address) => address,
        Err(error) => panic!("invalid test address: {error}"),
    }
}

fn vehicle() -> PairedVehicle {
    PairedVehicle {
        name: VehicleName::new("Sample vehicle".to_owned()),
        address: address("00:1E:B2:4C:7A:19"),
    }
}

fn other_vehicle() -> PairedVehicle {
    PairedVehicle {
        name: VehicleName::new("Other vehicle".to_owned()),
        address: address("00:1E:B2:4C:7A:20"),
    }
}

fn network() -> VehicleNetwork {
    let Some(access_point) = AccessPoint::new(
        "test-ap".to_owned(),
        "fixture-key".to_owned(),
        None,
        SecurityMode::Wpa2Personal,
    ) else {
        panic!("the test access point is invalid");
    };
    let Ok(endpoint) = ProjectionAddress::new("192.0.2.1", 5288) else {
        panic!("the test endpoint is invalid");
    };
    VehicleNetwork::new(access_point, endpoint, None)
}

fn remembered() -> RememberedVehicle {
    RememberedVehicle::connected(vehicle(), network(), None)
}

fn without_network() -> RememberedVehicle {
    RememberedVehicle::new(vehicle())
}

fn after(memory: &RememberedVehicle, events: &[TripEvent]) -> RememberedVehicle {
    events
        .iter()
        .fold(memory.clone(), |memory, event| memory.after(*event))
}

fn short_links() -> RememberedVehicle {
    let mut memory = remembered();
    while !memory.short_links().dial_gives_way() {
        memory = after(&memory, &[TripEvent::LinkUp, TripEvent::LinkDown]);
    }
    memory
}

const fn around(link: Link) -> Surroundings {
    Surroundings {
        link,
        audio: Audio::Settled,
        audio_profiles: ConnectedAudioProfiles {
            hands_free: false,
            media: false,
        },
        usb: UsbCable::Detached,
    }
}

fn link(link: Link) -> WaitInput {
    WaitInput::Link {
        vehicle: vehicle().address,
        link,
    }
}

fn audio_connected(profile: AudioProfile) -> WaitInput {
    WaitInput::AudioProfileConnected {
        vehicle: vehicle().address,
        profile,
    }
}

fn audio_disconnected(profile: AudioProfile) -> WaitInput {
    WaitInput::AudioProfileDisconnected {
        vehicle: vehicle().address,
        profile,
    }
}

fn audio_present(vehicle: BluetoothAddress, profile: AudioProfile) -> WaitInput {
    WaitInput::AudioProfilePresent { vehicle, profile }
}

fn ended(path: WirelessPath, result: PathResult) -> WaitInput {
    WaitInput::PathEnded { path, result }
}

fn stopped(path: WirelessPath) -> WaitInput {
    ended(path, PathResult::Stopped)
}

fn failed(path: WirelessPath, reason: FailureReason) -> WaitInput {
    ended(path, PathResult::Failed(reason))
}

const fn connect_tap(vehicle: PairedVehicle) -> WaitInput {
    WaitInput::ConnectTap {
        vehicle,
        link: Link::Unknown,
        audio: Audio::Settled,
        audio_profiles: ConnectedAudioProfiles {
            hands_free: false,
            media: false,
        },
    }
}

const fn connect_tap_with(vehicle: PairedVehicle, link: Link, audio: Audio) -> WaitInput {
    WaitInput::ConnectTap {
        vehicle,
        link,
        audio,
        audio_profiles: ConnectedAudioProfiles {
            hands_free: false,
            media: false,
        },
    }
}

fn step(wait: &mut VehicleWait, input: WaitInput, expected: &[WaitAction]) {
    assert_eq!(wait.apply(input), expected);
}

const fn stop_path(path: WirelessPath) -> WaitAction {
    WaitAction::Stop {
        path,
        mode: StopMode::Normal,
    }
}

fn handover_wifi(claimant: WirelessPath) -> WaitAction {
    WaitAction::Stop {
        path: REMEMBERED,
        mode: StopMode::HandoverWifi {
            claimant,
            vehicle: vehicle().address,
        },
    }
}

fn every_path_started() -> [WaitAction; 3] {
    [
        WaitAction::Start(LISTEN),
        WaitAction::Start(REMEMBERED),
        WaitAction::Start(DIAL),
    ]
}

fn started(memory: RememberedVehicle, surroundings: Surroundings) -> Vec<WaitAction> {
    VehicleWait::new(memory, surroundings).apply(WaitInput::WifiOn)
}

fn searching(
    memory: RememberedVehicle,
    surroundings: Surroundings,
    started: &[WaitAction],
) -> VehicleWait {
    let mut wait = VehicleWait::new(memory, surroundings);
    step(&mut wait, WaitInput::WifiOn, started);
    wait
}

fn projecting(memory: RememberedVehicle) -> VehicleWait {
    let mut wait = searching(memory, around(Link::Working), &every_path_started());
    step(&mut wait, WaitInput::Answered(DIAL), &[handover_wifi(DIAL)]);
    step(&mut wait, stopped(REMEMBERED), &[WaitAction::Grant(DIAL)]);
    step(
        &mut wait,
        ended(DIAL, PathResult::Connected(network())),
        &[WaitAction::Connected(DIAL)],
    );
    wait
}

#[test]
fn the_paths_start_in_order_listen_then_remembered_wifi_then_dial() {
    let wait = searching(remembered(), around(Link::Working), &every_path_started());

    assert_eq!(
        wait.shown(),
        Some(WaitShown::Connecting(WirelessStage::Bluetooth))
    );
}

#[test]
fn a_link_up_of_the_remembered_vehicle_starts_the_wait_by_itself() {
    let mut wait = VehicleWait::new(remembered(), around(Link::Down));
    assert_eq!(wait.shown(), None);

    let up = wait.apply(link(Link::Up));

    assert_eq!(
        up,
        [
            WaitAction::Remember(TripEvent::LinkUp),
            WaitAction::Start(LISTEN),
            WaitAction::Start(REMEMBERED),
            WaitAction::Held {
                path: DIAL,
                hold: Hold::LinkNotEncrypted,
            },
        ]
    );
}

#[test]
fn the_link_of_another_vehicle_is_not_followed() {
    let mut wait = VehicleWait::new(remembered(), around(Link::Down));

    let other = wait.apply(WaitInput::Link {
        vehicle: other_vehicle().address,
        link: Link::Up,
    });

    assert_eq!(other, []);
    assert_eq!(wait.shown(), None);
}

#[test]
fn a_vehicle_without_a_remembered_network_starts_no_remembered_wifi() {
    assert_eq!(
        started(without_network(), around(Link::Working)),
        [WaitAction::Start(LISTEN), WaitAction::Start(DIAL)]
    );
}

fn link_up_after_seen_down() -> VehicleWait {
    let mut wait = VehicleWait::new(remembered(), around(Link::Down));
    step(
        &mut wait,
        link(Link::Up),
        &[
            WaitAction::Remember(TripEvent::LinkUp),
            WaitAction::Start(LISTEN),
            WaitAction::Start(REMEMBERED),
            WaitAction::Held {
                path: DIAL,
                hold: Hold::LinkNotEncrypted,
            },
        ],
    );
    wait
}

#[test]
fn the_first_dial_waits_until_the_link_is_encrypted() {
    let mut wait = link_up_after_seen_down();
    assert_eq!(
        wait.shown(),
        Some(WaitShown::Connecting(WirelessStage::Bluetooth))
    );

    let encrypted = wait.apply(link(Link::Working));

    assert_eq!(encrypted, [WaitAction::Start(DIAL)]);
}

#[test]
fn a_link_already_up_at_the_start_dials_at_once_since_its_encryption_may_have_passed_unseen() {
    assert_eq!(
        started(remembered(), around(Link::Up)),
        every_path_started()
    );
}

#[test]
fn a_link_first_reported_up_dials_at_once_since_its_encryption_may_have_passed_unseen() {
    let mut wait = VehicleWait::new(remembered(), around(Link::Unknown));

    let up = wait.apply(link(Link::Up));

    assert_eq!(
        up,
        [
            WaitAction::Remember(TripEvent::LinkUp),
            WaitAction::Start(LISTEN),
            WaitAction::Start(REMEMBERED),
            WaitAction::Start(DIAL),
        ]
    );
}

#[test]
fn a_dial_started_before_an_unseen_encryption_is_dialled_again_once_the_encryption_is_reported() {
    let mut wait = VehicleWait::new(remembered(), around(Link::Unknown));
    step(
        &mut wait,
        link(Link::Up),
        &[
            WaitAction::Remember(TripEvent::LinkUp),
            WaitAction::Start(LISTEN),
            WaitAction::Start(REMEMBERED),
            WaitAction::Start(DIAL),
        ],
    );
    step(
        &mut wait,
        failed(DIAL, FailureReason::ConnectionFailed),
        &[],
    );

    let encrypted = wait.apply(link(Link::Working));

    assert_eq!(encrypted, [WaitAction::Start(DIAL)]);
}

#[test]
fn a_connected_hands_free_profile_also_ends_the_wait_for_encryption() {
    let mut wait = link_up_after_seen_down();

    let hands_free = wait.apply(audio_connected(AudioProfile::HandsFree));

    assert_eq!(hands_free, [WaitAction::Start(DIAL)]);
}

#[test]
fn a_dial_after_the_first_does_not_wait_for_encryption() {
    let mut wait = searching(
        without_network(),
        around(Link::Working),
        &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
    );
    step(
        &mut wait,
        failed(DIAL, FailureReason::ConnectionFailed),
        &[],
    );

    let up_again = wait.apply(link(Link::Up));

    assert_eq!(
        up_again,
        [
            WaitAction::Remember(TripEvent::LinkUp),
            WaitAction::Start(DIAL),
        ]
    );
}

#[test]
fn changing_audio_connections_hold_the_dial_until_they_settle() {
    let surroundings = Surroundings {
        audio: Audio::Changing,
        ..around(Link::Working)
    };
    let mut wait = searching(
        remembered(),
        surroundings,
        &[
            WaitAction::Start(LISTEN),
            WaitAction::Start(REMEMBERED),
            WaitAction::Held {
                path: DIAL,
                hold: Hold::AudioChanging,
            },
        ],
    );

    let settled = wait.apply(WaitInput::Audio {
        vehicle: vehicle().address,
        audio: Audio::Settled,
    });

    assert_eq!(settled, [WaitAction::Start(DIAL)]);
}

#[test]
fn a_hold_a_person_lifts_is_named_before_one_that_clears_by_itself() {
    let surroundings = Surroundings {
        audio: Audio::Changing,
        usb: UsbCable::Vehicle(VehicleApproval::Needed),
        ..around(Link::Up)
    };

    assert_eq!(
        started(remembered(), surroundings),
        [
            WaitAction::Start(LISTEN),
            WaitAction::Held {
                path: REMEMBERED,
                hold: Hold::UsbAttached,
            },
            WaitAction::Held {
                path: DIAL,
                hold: Hold::UsbAttached,
            },
        ]
    );
}

#[test]
fn a_vehicle_on_the_cable_holds_every_path_but_listen_and_shows_listening() {
    for approval in [VehicleApproval::Granted, VehicleApproval::Needed] {
        let surroundings = Surroundings {
            usb: UsbCable::Vehicle(approval),
            ..around(Link::Working)
        };
        let mut wait = searching(
            remembered(),
            surroundings,
            &[
                WaitAction::Start(LISTEN),
                WaitAction::Held {
                    path: REMEMBERED,
                    hold: Hold::UsbAttached,
                },
                WaitAction::Held {
                    path: DIAL,
                    hold: Hold::UsbAttached,
                },
            ],
        );
        assert_eq!(wait.shown(), Some(WaitShown::Listening));

        let detached = wait.apply(WaitInput::Usb(UsbCable::Detached));

        assert_eq!(
            detached,
            [WaitAction::Start(REMEMBERED), WaitAction::Start(DIAL)]
        );
    }
}

#[test]
fn a_vehicle_whose_cable_approval_was_refused_holds_nothing() {
    let surroundings = Surroundings {
        usb: UsbCable::Vehicle(VehicleApproval::Refused),
        ..around(Link::Working)
    };

    assert_eq!(started(remembered(), surroundings), every_path_started());
}

#[test]
fn a_connect_tap_lifts_the_hold_of_a_vehicle_on_the_cable() {
    let surroundings = Surroundings {
        usb: UsbCable::Vehicle(VehicleApproval::Needed),
        ..around(Link::Working)
    };
    let mut wait = VehicleWait::new(remembered(), surroundings);

    let tap = wait.apply(connect_tap(vehicle()));

    assert_eq!(tap, every_path_started());
}

#[test]
fn a_vehicle_plugged_in_during_the_wait_stops_the_running_paths_until_it_is_pulled() {
    let mut wait = searching(remembered(), around(Link::Working), &every_path_started());
    step(
        &mut wait,
        WaitInput::Usb(UsbCable::Vehicle(VehicleApproval::Granted)),
        &[stop_path(REMEMBERED), stop_path(DIAL)],
    );
    step(
        &mut wait,
        stopped(REMEMBERED),
        &[WaitAction::Held {
            path: REMEMBERED,
            hold: Hold::UsbAttached,
        }],
    );
    step(
        &mut wait,
        stopped(DIAL),
        &[WaitAction::Held {
            path: DIAL,
            hold: Hold::UsbAttached,
        }],
    );

    let pulled = wait.apply(WaitInput::Usb(UsbCable::Detached));

    assert_eq!(
        pulled,
        [WaitAction::Start(REMEMBERED), WaitAction::Start(DIAL)]
    );
}

#[test]
fn short_links_make_the_dial_wait_for_the_remembered_wifi() {
    let mut wait = searching(
        short_links(),
        around(Link::Working),
        &[
            WaitAction::Start(LISTEN),
            WaitAction::Start(REMEMBERED),
            WaitAction::Held {
                path: DIAL,
                hold: Hold::ShortLinks,
            },
        ],
    );

    let gave_up = wait.apply(failed(REMEMBERED, FailureReason::WifiNotJoined));

    assert_eq!(gave_up, [WaitAction::Start(DIAL)]);
}

#[test]
fn a_remembered_wifi_that_never_reached_the_endpoint_is_tried_again_at_the_next_sighting() {
    for end in [
        stopped(REMEMBERED),
        failed(REMEMBERED, FailureReason::WifiNotJoined),
    ] {
        let mut wait = searching(remembered(), around(Link::Working), &every_path_started());
        step(&mut wait, end, &[]);

        let sighted = wait.apply(WaitInput::WifiOn);

        assert_eq!(sighted, [WaitAction::Start(REMEMBERED)]);
    }
}

#[test]
fn a_remembered_endpoint_that_stayed_silent_is_not_tried_again_in_the_same_wait() {
    let mut wait = searching(remembered(), around(Link::Working), &every_path_started());
    step(
        &mut wait,
        WaitInput::Stage {
            path: REMEMBERED,
            stage: WirelessStage::Projection,
        },
        &[],
    );
    step(
        &mut wait,
        failed(REMEMBERED, FailureReason::ConnectionFailed),
        &[],
    );

    let sighted = wait.apply(WaitInput::WifiOn);

    assert_eq!(sighted, []);
}

fn drive_link_that_drops_before_it_works(wait: &mut VehicleWait) {
    for input in [
        link(Link::Up),
        link(Link::Working),
        audio_connected(AudioProfile::HandsFree),
        link(Link::Down),
    ] {
        let _paths_follow_the_link = wait.apply(input);
    }
    for path in WirelessPath::START_ORDER {
        let _the_ended_wait_starts_nothing = wait.apply(stopped(path));
    }
}

#[test]
fn encrypted_links_with_hands_free_that_drop_before_working_count_as_short() {
    let mut wait = VehicleWait::new(remembered(), around(Link::Down));

    for in_a_row in 1..=3 {
        drive_link_that_drops_before_it_works(&mut wait);
        assert_eq!(wait.memory().short_links().in_a_row(), in_a_row);
    }

    assert!(wait.memory().short_links().dial_gives_way());
    assert_eq!(
        wait.apply(link(Link::Up)),
        [
            WaitAction::Remember(TripEvent::LinkUp),
            WaitAction::Start(LISTEN),
            WaitAction::Start(REMEMBERED),
            WaitAction::Held {
                path: DIAL,
                hold: Hold::ShortLinks,
            },
        ]
    );
}

#[test]
fn an_encrypted_link_keeps_the_dial_giving_way_to_the_remembered_wifi() {
    let mut wait = searching(
        short_links(),
        around(Link::Up),
        &[
            WaitAction::Start(LISTEN),
            WaitAction::Start(REMEMBERED),
            WaitAction::Held {
                path: DIAL,
                hold: Hold::ShortLinks,
            },
        ],
    );

    let encrypted = wait.apply(link(Link::Working));

    assert_eq!(encrypted, [WaitAction::Remember(TripEvent::LinkUp)]);
    assert!(wait.memory().short_links().dial_gives_way());
}

#[test]
fn a_link_that_carried_the_vehicle_answer_ends_the_short_links() {
    let mut wait = searching(
        short_links(),
        around(Link::Working),
        &[
            WaitAction::Start(LISTEN),
            WaitAction::Start(REMEMBERED),
            WaitAction::Held {
                path: DIAL,
                hold: Hold::ShortLinks,
            },
        ],
    );

    let answer = wait.apply(WaitInput::Answered(LISTEN));

    assert_eq!(
        answer,
        [
            handover_wifi(LISTEN),
            WaitAction::Remember(TripEvent::LinkCarried),
        ]
    );
    assert_eq!(wait.memory().short_links().in_a_row(), 0);
}

#[test]
fn a_silent_remembered_endpoint_gives_way_to_the_held_dial_when_the_vehicle_shows_up() {
    let mut wait = VehicleWait::new(short_links(), around(Link::Down));
    step(
        &mut wait,
        link(Link::Up),
        &[
            WaitAction::Remember(TripEvent::LinkUp),
            WaitAction::Start(LISTEN),
            WaitAction::Start(REMEMBERED),
            WaitAction::Held {
                path: DIAL,
                hold: Hold::ShortLinks,
            },
        ],
    );
    step(
        &mut wait,
        WaitInput::Stage {
            path: REMEMBERED,
            stage: WirelessStage::Projection,
        },
        &[],
    );

    step(
        &mut wait,
        WaitInput::WifiOn,
        &[
            handover_wifi(DIAL),
            WaitAction::Held {
                path: DIAL,
                hold: Hold::LinkNotEncrypted,
            },
        ],
    );
    step(&mut wait, stopped(REMEMBERED), &[]);
    step(&mut wait, link(Link::Working), &[WaitAction::Start(DIAL)]);
    step(
        &mut wait,
        failed(DIAL, FailureReason::ConnectionFailed),
        &[],
    );

    let again = wait.apply(WaitInput::WifiOn);

    assert_eq!(again, [WaitAction::Start(DIAL)]);
}

#[test]
fn the_first_answer_owns_the_vehicle_keeps_listen_alive_and_is_granted_once_other_dials_stop() {
    let mut wait = searching(remembered(), around(Link::Working), &every_path_started());

    step(&mut wait, WaitInput::Answered(DIAL), &[handover_wifi(DIAL)]);
    step(&mut wait, WaitInput::Answered(REMEMBERED), &[]);

    let last = wait.apply(failed(REMEMBERED, FailureReason::ConnectionFailed));

    assert_eq!(last, [WaitAction::Grant(DIAL)]);
}

#[test]
fn an_answer_over_bluetooth_also_stops_the_remembered_wifi() {
    let mut wait = searching(remembered(), around(Link::Working), &every_path_started());

    let answer = wait.apply(WaitInput::Answered(LISTEN));

    assert_eq!(answer, [handover_wifi(LISTEN), stop_path(DIAL)]);
}

#[test]
fn a_later_answer_gets_no_grant_while_another_path_owns_the_vehicle() {
    let mut wait = searching(
        without_network(),
        around(Link::Working),
        &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
    );
    step(&mut wait, WaitInput::Answered(LISTEN), &[stop_path(DIAL)]);

    assert_eq!(wait.apply(WaitInput::Answered(DIAL)), []);
    assert_eq!(wait.apply(stopped(DIAL)), [WaitAction::Grant(LISTEN)]);
}

#[test]
fn a_connected_owner_remembers_the_network_and_starts_nothing_while_it_projects() {
    let memory = short_links();
    let mut wait = searching(
        memory.clone(),
        around(Link::Working),
        &[
            WaitAction::Start(LISTEN),
            WaitAction::Start(REMEMBERED),
            WaitAction::Held {
                path: DIAL,
                hold: Hold::ShortLinks,
            },
        ],
    );
    step(
        &mut wait,
        WaitInput::Answered(REMEMBERED),
        &[WaitAction::Grant(REMEMBERED)],
    );

    let connected = wait.apply(ended(REMEMBERED, PathResult::Connected(network())));

    assert_eq!(connected, [WaitAction::Connected(REMEMBERED)]);
    assert_eq!(wait.shown(), Some(WaitShown::Projecting));
    assert_eq!(wait.memory().network(), Some(&network()));
    assert_eq!(wait.memory().short_links(), memory.short_links());
    assert_eq!(
        wait.apply(link(Link::Up)),
        [WaitAction::Remember(TripEvent::LinkUp)]
    );
}

#[test]
fn a_projection_ended_on_the_vehicle_pauses_dials_and_listening_goes_on() {
    let mut wait = projecting(remembered());

    let ended_on_vehicle = wait.apply(WaitInput::ProjectionEnded(ProjectionEnd::ByPersonOnVehicle));

    assert_eq!(
        ended_on_vehicle,
        [WaitAction::Remember(TripEvent::EndedOnVehicle)]
    );
    assert!(wait.memory().trip().dials_paused());
    assert_eq!(wait.shown(), Some(WaitShown::Listening));
    let sighted = wait.apply(WaitInput::WifiOn);
    assert_eq!(
        sighted,
        [
            WaitAction::Held {
                path: REMEMBERED,
                hold: Hold::DialsPaused,
            },
            WaitAction::Held {
                path: DIAL,
                hold: Hold::DialsPaused,
            },
        ]
    );
    assert_eq!(wait.shown(), Some(WaitShown::Listening));
}

#[test]
fn the_link_down_after_a_projection_ended_on_the_vehicle_lifts_the_pause_with_the_wait() {
    let mut wait = projecting(remembered());
    step(
        &mut wait,
        WaitInput::ProjectionEnded(ProjectionEnd::ByPersonOnVehicle),
        &[WaitAction::Remember(TripEvent::EndedOnVehicle)],
    );

    let down = wait.apply(link(Link::Down));

    assert_eq!(
        down,
        [
            WaitAction::Remember(TripEvent::LinkDown),
            WaitAction::End(WaitEnd::VehicleGone),
        ]
    );
    assert!(!wait.memory().trip().dials_paused());
    assert_eq!(wait.shown(), None);
}

#[test]
fn a_lost_projection_listens_and_the_next_sighting_dials() {
    let mut wait = projecting(remembered());

    let lost = wait.apply(WaitInput::ProjectionEnded(ProjectionEnd::Lost));
    assert_eq!(lost, []);
    assert_eq!(wait.shown(), Some(WaitShown::Listening));

    let sighted = wait.apply(WaitInput::WifiOn);

    assert_eq!(
        sighted,
        [WaitAction::Start(REMEMBERED), WaitAction::Start(DIAL)]
    );
}

#[test]
fn a_projection_that_ends_after_the_link_went_down_ends_the_wait_without_a_pause() {
    let mut wait = projecting(remembered());
    step(&mut wait, link(Link::Down), &[]);

    let lost = wait.apply(WaitInput::ProjectionEnded(ProjectionEnd::ByPersonOnVehicle));

    assert_eq!(lost, [WaitAction::End(WaitEnd::VehicleGone)]);
    assert!(!wait.memory().trip().ended_on_vehicle());
}

#[test]
fn a_failure_a_person_fixes_ends_the_wait_and_the_next_sighting_only_listens() {
    for reason in [
        FailureReason::VpnCoversVehicle,
        FailureReason::VpnRequired,
        FailureReason::VehicleNotPaired,
        FailureReason::CheckDevice,
        FailureReason::SetupUnsupported,
    ] {
        let mut wait = searching(remembered(), around(Link::Working), &every_path_started());

        let mut expected_end = vec![WaitAction::Remember(TripEvent::NeedsPerson)];
        if reason == FailureReason::VehicleNotPaired {
            expected_end.push(stop_path(LISTEN));
        }
        expected_end.push(stop_path(DIAL));
        if reason == FailureReason::VehicleNotPaired {
            expected_end.push(WaitAction::CloseListenServer);
        }
        expected_end.push(WaitAction::End(WaitEnd::NeedsPerson(reason)));
        step(&mut wait, failed(REMEMBERED, reason), &expected_end);
        assert!(wait.memory().trip().needs_person());
        assert_eq!(wait.shown(), None);

        step(
            &mut wait,
            link(Link::Up),
            &[
                WaitAction::Remember(TripEvent::LinkUp),
                WaitAction::Held {
                    path: REMEMBERED,
                    hold: Hold::DialsPaused,
                },
            ],
        );
        if reason == FailureReason::VehicleNotPaired {
            step(&mut wait, stopped(LISTEN), &[WaitAction::Start(LISTEN)]);
        }
        step(
            &mut wait,
            stopped(DIAL),
            &[WaitAction::Held {
                path: DIAL,
                hold: Hold::DialsPaused,
            }],
        );
    }
}

fn owned_by(owner: WirelessPath) -> VehicleWait {
    let mut wait = searching(remembered(), around(Link::Working), &every_path_started());
    let others: Vec<WirelessPath> = WirelessPath::START_ORDER
        .into_iter()
        .filter(|path| *path != owner && *path != LISTEN)
        .collect();
    let answer: Vec<WaitAction> = others
        .iter()
        .copied()
        .map(|other| {
            if other == REMEMBERED && owner.uses_bluetooth() {
                handover_wifi(owner)
            } else {
                stop_path(other)
            }
        })
        .collect();
    step(&mut wait, WaitInput::Answered(owner), &answer);
    for (index, other) in others.iter().copied().enumerate() {
        let expected = if index + 1 == others.len() {
            vec![WaitAction::Grant(owner)]
        } else {
            Vec::new()
        };
        step(&mut wait, stopped(other), &expected);
    }
    wait
}

#[test]
fn a_vehicle_that_refuses_after_it_answered_is_not_dialled_again_before_the_next_sighting() {
    for owner in [LISTEN, DIAL] {
        for reason in [
            FailureReason::ConnectionFailed,
            FailureReason::WifiNotJoined,
        ] {
            let mut wait = owned_by(owner);

            let refused = wait.apply(failed(owner, reason));

            let expected = if owner == LISTEN {
                vec![WaitAction::Start(LISTEN)]
            } else {
                Vec::new()
            };
            assert_eq!(refused, expected);
            assert_eq!(wait.shown(), Some(WaitShown::Listening));
            assert_eq!(
                wait.apply(WaitInput::WifiOn),
                [WaitAction::Start(REMEMBERED), WaitAction::Start(DIAL)]
            );
        }
    }
}

#[test]
fn a_failure_after_the_answer_keeps_listening_and_dials_at_the_next_sighting() {
    let mut wait = owned_by(DIAL);
    step(
        &mut wait,
        failed(DIAL, FailureReason::ConnectionFailed),
        &[],
    );
    step(
        &mut wait,
        WaitInput::Stage {
            path: LISTEN,
            stage: WirelessStage::Bluetooth,
        },
        &[],
    );

    let hands_free = wait.apply(audio_connected(AudioProfile::HandsFree));

    assert_eq!(
        hands_free,
        [
            WaitAction::Remember(TripEvent::LinkUp),
            WaitAction::Start(REMEMBERED),
            WaitAction::Start(DIAL),
        ]
    );
}

#[test]
fn a_failure_after_the_answer_dials_again_on_a_connect_tap() {
    let mut wait = owned_by(LISTEN);
    step(
        &mut wait,
        failed(LISTEN, FailureReason::ConnectionFailed),
        &[WaitAction::Start(LISTEN)],
    );

    let tap = wait.apply(connect_tap(vehicle()));

    assert_eq!(
        tap,
        [WaitAction::Start(REMEMBERED), WaitAction::Start(DIAL)]
    );
}

#[test]
fn a_failed_remembered_wifi_owner_is_not_tried_again_in_the_same_wait() {
    let mut wait = searching(remembered(), around(Link::Working), &every_path_started());
    step(
        &mut wait,
        WaitInput::Answered(REMEMBERED),
        &[stop_path(DIAL)],
    );
    step(&mut wait, stopped(DIAL), &[WaitAction::Grant(REMEMBERED)]);

    let retried = wait.apply(failed(REMEMBERED, FailureReason::ConnectionFailed));

    assert_eq!(retried, []);
    assert_eq!(wait.apply(WaitInput::WifiOn), [WaitAction::Start(DIAL)]);
}

#[test]
fn the_link_down_while_a_bluetooth_path_owns_the_vehicle_stops_it_and_ends_the_wait() {
    let paused = after(
        &remembered(),
        &[TripEvent::LinkUp, TripEvent::EndedOnVehicle],
    );
    let mut wait = searching(
        paused,
        around(Link::Working),
        &[
            WaitAction::Start(LISTEN),
            WaitAction::Held {
                path: REMEMBERED,
                hold: Hold::DialsPaused,
            },
            WaitAction::Held {
                path: DIAL,
                hold: Hold::DialsPaused,
            },
        ],
    );
    step(
        &mut wait,
        WaitInput::Answered(LISTEN),
        &[
            WaitAction::Remember(TripEvent::LinkCarried),
            WaitAction::Grant(LISTEN),
        ],
    );

    let down = wait.apply(link(Link::Down));

    assert_eq!(
        down,
        [
            WaitAction::Remember(TripEvent::LinkDown),
            stop_path(LISTEN),
            WaitAction::End(WaitEnd::VehicleGone),
        ]
    );
    assert_eq!(
        wait.memory().trip(),
        RememberedVehicle::new(vehicle()).trip()
    );
    assert_eq!(wait.shown(), None);
    assert_eq!(wait.apply(stopped(LISTEN)), [WaitAction::Start(LISTEN)]);
}

#[test]
fn the_link_down_while_the_remembered_wifi_owns_the_vehicle_stops_it_and_ends_the_wait() {
    let mut wait = owned_by(REMEMBERED);

    let down = wait.apply(link(Link::Down));

    assert_eq!(
        down,
        [stop_path(REMEMBERED), WaitAction::End(WaitEnd::VehicleGone)]
    );
    assert_eq!(wait.shown(), None);
    assert_eq!(wait.apply(stopped(REMEMBERED)), []);
}

#[test]
fn a_vehicle_plugged_in_while_a_path_owns_the_vehicle_stops_that_path_until_it_is_pulled() {
    let mut wait = owned_by(DIAL);
    step(
        &mut wait,
        WaitInput::Usb(UsbCable::Vehicle(VehicleApproval::Granted)),
        &[stop_path(DIAL)],
    );
    step(
        &mut wait,
        stopped(DIAL),
        &[WaitAction::Held {
            path: DIAL,
            hold: Hold::UsbAttached,
        }],
    );
    assert_eq!(wait.shown(), Some(WaitShown::Listening));

    let pulled = wait.apply(WaitInput::Usb(UsbCable::Detached));

    assert_eq!(
        pulled,
        [WaitAction::Start(REMEMBERED), WaitAction::Start(DIAL)]
    );
}

#[test]
fn a_finished_projection_ends_the_connect_tap_so_later_sightings_respect_the_cable() {
    let surroundings = Surroundings {
        usb: UsbCable::Vehicle(VehicleApproval::Needed),
        ..around(Link::Working)
    };
    let mut wait = VehicleWait::new(remembered(), surroundings);
    step(&mut wait, connect_tap(vehicle()), &every_path_started());
    step(&mut wait, WaitInput::Answered(DIAL), &[handover_wifi(DIAL)]);
    step(&mut wait, stopped(REMEMBERED), &[WaitAction::Grant(DIAL)]);
    step(
        &mut wait,
        ended(DIAL, PathResult::Connected(network())),
        &[WaitAction::Connected(DIAL)],
    );
    step(
        &mut wait,
        WaitInput::ProjectionEnded(ProjectionEnd::Lost),
        &[],
    );

    let sighted = wait.apply(WaitInput::WifiOn);

    assert_eq!(
        sighted,
        [
            WaitAction::Held {
                path: REMEMBERED,
                hold: Hold::UsbAttached,
            },
            WaitAction::Held {
                path: DIAL,
                hold: Hold::UsbAttached,
            },
        ]
    );
}

#[test]
fn in_flight_bluetooth_dial_is_not_aborted_by_audio_profile_or_link_events() {
    for stage in [None, Some(WirelessStage::Bluetooth)] {
        for sighting in [
            audio_connected(AudioProfile::HandsFree),
            audio_connected(AudioProfile::Media),
            link(Link::Working),
            link(Link::Up),
        ] {
            let mut wait = searching(
                without_network(),
                around(Link::Working),
                &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
            );
            if let Some(stage) = stage {
                step(&mut wait, WaitInput::Stage { path: DIAL, stage }, &[]);
            }

            let actions = wait.apply(sighting);
            assert_eq!(actions, [WaitAction::Remember(TripEvent::LinkUp)]);
            assert_eq!(
                wait.shown(),
                Some(WaitShown::Connecting(WirelessStage::Bluetooth))
            );
        }
    }
}

#[test]
fn duplicate_link_and_already_connected_profile_events_do_not_restart_silent_dial() {
    let mut wait = searching(
        without_network(),
        Surroundings {
            audio_profiles: ConnectedAudioProfiles {
                hands_free: true,
                media: false,
            },
            ..around(Link::Working)
        },
        &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
    );
    step(
        &mut wait,
        WaitInput::Stage {
            path: DIAL,
            stage: WirelessStage::WifiDetails,
        },
        &[],
    );

    step(
        &mut wait,
        link(Link::Working),
        &[WaitAction::Remember(TripEvent::LinkUp)],
    );
    step(&mut wait, link(Link::Up), &[]);
    step(&mut wait, link(Link::Up), &[]);
    step(
        &mut wait,
        audio_present(vehicle().address, AudioProfile::Media),
        &[],
    );
    step(&mut wait, audio_connected(AudioProfile::HandsFree), &[]);
    step(&mut wait, audio_connected(AudioProfile::Media), &[]);
    assert_eq!(
        wait.shown(),
        Some(WaitShown::Connecting(WirelessStage::WifiDetails))
    );
}

#[test]
fn initial_audio_profile_connects_do_not_restart_silent_wifi_details_dial() {
    let mut wait = VehicleWait::new(without_network(), around(Link::Down));
    step(
        &mut wait,
        link(Link::Up),
        &[
            WaitAction::Remember(TripEvent::LinkUp),
            WaitAction::Start(LISTEN),
            WaitAction::Held {
                path: DIAL,
                hold: Hold::LinkNotEncrypted,
            },
        ],
    );
    step(&mut wait, link(Link::Working), &[WaitAction::Start(DIAL)]);
    step(
        &mut wait,
        WaitInput::Stage {
            path: DIAL,
            stage: WirelessStage::WifiDetails,
        },
        &[],
    );

    step(&mut wait, audio_connected(AudioProfile::HandsFree), &[]);
    step(&mut wait, audio_connected(AudioProfile::Media), &[]);
    assert_eq!(
        wait.shown(),
        Some(WaitShown::Connecting(WirelessStage::WifiDetails))
    );
}

#[test]
fn audio_profile_reconnect_after_disconnect_restarts_silent_wifi_details_dial_once() {
    let mut wait = searching(
        without_network(),
        Surroundings {
            audio_profiles: ConnectedAudioProfiles {
                hands_free: true,
                media: false,
            },
            ..around(Link::Working)
        },
        &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
    );
    step(
        &mut wait,
        WaitInput::Stage {
            path: DIAL,
            stage: WirelessStage::WifiDetails,
        },
        &[],
    );

    step(
        &mut wait,
        audio_connected(AudioProfile::Media),
        &[WaitAction::Remember(TripEvent::LinkUp)],
    );
    assert_eq!(
        wait.shown(),
        Some(WaitShown::Connecting(WirelessStage::WifiDetails))
    );

    step(&mut wait, audio_disconnected(AudioProfile::HandsFree), &[]);
    step(
        &mut wait,
        audio_connected(AudioProfile::HandsFree),
        &[stop_path(DIAL)],
    );
    step(&mut wait, stopped(DIAL), &[WaitAction::Start(DIAL)]);
    step(
        &mut wait,
        WaitInput::Stage {
            path: DIAL,
            stage: WirelessStage::WifiDetails,
        },
        &[],
    );

    step(&mut wait, audio_connected(AudioProfile::HandsFree), &[]);
    step(&mut wait, audio_connected(AudioProfile::Media), &[]);
    assert_eq!(
        wait.shown(),
        Some(WaitShown::Connecting(WirelessStage::WifiDetails))
    );
}

#[test]
fn unconnected_profile_disconnect_does_not_restart_silent_wifi_details_dial() {
    let mut wait = searching(
        without_network(),
        around(Link::Working),
        &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
    );
    step(
        &mut wait,
        WaitInput::Stage {
            path: DIAL,
            stage: WirelessStage::WifiDetails,
        },
        &[],
    );

    step(&mut wait, audio_disconnected(AudioProfile::HandsFree), &[]);
    step(
        &mut wait,
        audio_connected(AudioProfile::HandsFree),
        &[WaitAction::Remember(TripEvent::LinkUp)],
    );
    assert_eq!(
        wait.shown(),
        Some(WaitShown::Connecting(WirelessStage::WifiDetails))
    );
}

#[test]
fn link_down_recovery_restarts_silent_wifi_details_dial() {
    for recovery in [link(Link::Up), link(Link::Working)] {
        let mut wait = VehicleWait::new(without_network(), around(Link::Down));
        step(
            &mut wait,
            connect_tap(vehicle()),
            &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
        );
        step(
            &mut wait,
            WaitInput::Stage {
                path: DIAL,
                stage: WirelessStage::WifiDetails,
            },
            &[],
        );

        step(
            &mut wait,
            recovery,
            &[WaitAction::Remember(TripEvent::LinkUp), stop_path(DIAL)],
        );
        step(&mut wait, stopped(DIAL), &[WaitAction::Start(DIAL)]);
    }
}

#[test]
fn dial_that_progressed_past_wifi_details_is_not_disturbed_by_new_profile_or_recovery() {
    for stage in [
        WirelessStage::VehicleWifiStart,
        WirelessStage::WifiJoin,
        WirelessStage::Projection,
    ] {
        let mut wait = searching(
            without_network(),
            around(Link::Working),
            &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
        );
        step(&mut wait, WaitInput::Stage { path: DIAL, stage }, &[]);

        let profile_connect = wait.apply(audio_connected(AudioProfile::Media));
        assert_eq!(profile_connect, [WaitAction::Remember(TripEvent::LinkUp)]);
        assert_eq!(wait.shown(), Some(WaitShown::Connecting(stage)));
    }
}

#[test]
fn a_dial_that_failed_before_an_answer_shows_listening_until_the_next_sighting_dials_again() {
    let mut wait = searching(
        without_network(),
        around(Link::Working),
        &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
    );

    step(
        &mut wait,
        failed(DIAL, FailureReason::ConnectionFailed),
        &[],
    );
    assert_eq!(wait.shown(), Some(WaitShown::Listening));

    let sighted = wait.apply(audio_connected(AudioProfile::HandsFree));

    assert_eq!(
        sighted,
        [
            WaitAction::Remember(TripEvent::LinkUp),
            WaitAction::Start(DIAL),
        ]
    );
}

#[test]
fn the_link_down_of_a_vehicle_nobody_answered_for_ends_the_wait_and_counts_a_short_link() {
    let mut wait = VehicleWait::new(remembered(), around(Link::Down));
    step(
        &mut wait,
        link(Link::Up),
        &[
            WaitAction::Remember(TripEvent::LinkUp),
            WaitAction::Start(LISTEN),
            WaitAction::Start(REMEMBERED),
            WaitAction::Held {
                path: DIAL,
                hold: Hold::LinkNotEncrypted,
            },
        ],
    );

    let down = wait.apply(link(Link::Down));

    assert_eq!(
        down,
        [
            WaitAction::Remember(TripEvent::LinkDown),
            stop_path(REMEMBERED),
            WaitAction::End(WaitEnd::VehicleGone),
        ]
    );
    assert_eq!(
        wait.memory().short_links(),
        after(&remembered(), &[TripEvent::LinkUp, TripEvent::LinkDown]).short_links()
    );
}

#[test]
fn bluetooth_turned_off_ends_a_search_at_once() {
    let mut wait = searching(remembered(), around(Link::Working), &every_path_started());

    let off = wait.apply(WaitInput::BluetoothOff);

    assert_eq!(
        off,
        [
            stop_path(LISTEN),
            stop_path(REMEMBERED),
            stop_path(DIAL),
            WaitAction::CloseListenServer,
            WaitAction::End(WaitEnd::BluetoothOff),
        ]
    );
}

#[test]
fn bluetooth_turned_off_leaves_a_projection_alone_and_ends_the_wait_once_it_ended() {
    let mut wait = projecting(remembered());

    step(
        &mut wait,
        WaitInput::BluetoothOff,
        &[stop_path(LISTEN), WaitAction::CloseListenServer],
    );
    assert_eq!(wait.shown(), Some(WaitShown::Projecting));

    let lost = wait.apply(WaitInput::ProjectionEnded(ProjectionEnd::Lost));

    assert_eq!(lost, [WaitAction::End(WaitEnd::BluetoothOff)]);
}

#[test]
fn bluetooth_turned_off_while_the_remembered_wifi_owns_the_vehicle_lets_it_project() {
    let mut wait = searching(remembered(), around(Link::Working), &every_path_started());
    step(
        &mut wait,
        WaitInput::Answered(REMEMBERED),
        &[stop_path(DIAL)],
    );
    step(
        &mut wait,
        WaitInput::BluetoothOff,
        &[stop_path(LISTEN), WaitAction::CloseListenServer],
    );
    step(&mut wait, stopped(LISTEN), &[]);
    step(&mut wait, stopped(DIAL), &[WaitAction::Grant(REMEMBERED)]);
    step(
        &mut wait,
        ended(REMEMBERED, PathResult::Connected(network())),
        &[WaitAction::Connected(REMEMBERED)],
    );

    let lost = wait.apply(WaitInput::ProjectionEnded(ProjectionEnd::Lost));

    assert_eq!(lost, [WaitAction::End(WaitEnd::BluetoothOff)]);
}

#[test]
fn a_stop_on_the_device_keeps_listening_and_suppresses_auto_dialing_until_link_goes_down() {
    let mut wait = searching(remembered(), around(Link::Working), &every_path_started());

    step(
        &mut wait,
        WaitInput::Stop,
        &[
            WaitAction::Remember(TripEvent::StoppedByUser),
            stop_path(REMEMBERED),
            stop_path(DIAL),
            WaitAction::End(WaitEnd::StoppedByUser),
        ],
    );
    step(&mut wait, stopped(REMEMBERED), &[]);
    step(&mut wait, stopped(DIAL), &[]);
    assert_eq!(wait.shown(), Some(WaitShown::Listening));

    step(
        &mut wait,
        link(Link::Up),
        &[
            WaitAction::Remember(TripEvent::LinkUp),
            WaitAction::Held {
                path: REMEMBERED,
                hold: Hold::DialsPaused,
            },
            WaitAction::Held {
                path: DIAL,
                hold: Hold::DialsPaused,
            },
        ],
    );
    step(
        &mut wait,
        link(Link::Down),
        &[
            WaitAction::Remember(TripEvent::LinkDown),
            WaitAction::End(WaitEnd::VehicleGone),
        ],
    );

    let new_trip = wait.apply(link(Link::Up));

    assert_eq!(
        new_trip,
        [
            WaitAction::Remember(TripEvent::LinkUp),
            WaitAction::Start(REMEMBERED),
            WaitAction::Held {
                path: DIAL,
                hold: Hold::LinkNotEncrypted,
            },
        ]
    );
}

#[test]
fn app_opened_does_not_override_stopped_by_user_and_keeps_listen_running() {
    let stopped_memory = after(&remembered(), &[TripEvent::StoppedByUser]);
    let mut wait = VehicleWait::new(stopped_memory, around(Link::Working));

    step(
        &mut wait,
        WaitInput::AppOpened,
        &[WaitAction::Start(LISTEN)],
    );
    assert!(wait.memory().trip().stopped_by_user());
    assert_eq!(wait.shown(), Some(WaitShown::Listening));

    let sighted = wait.apply(WaitInput::WifiOn);
    assert_eq!(
        sighted,
        [
            WaitAction::Held {
                path: REMEMBERED,
                hold: Hold::DialsPaused,
            },
            WaitAction::Held {
                path: DIAL,
                hold: Hold::DialsPaused,
            },
        ]
    );
}

#[test]
fn a_stop_while_a_path_owns_the_vehicle_stops_that_path_and_keeps_listen_open() {
    let mut wait = searching(
        without_network(),
        around(Link::Working),
        &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
    );
    step(
        &mut wait,
        WaitInput::Answered(DIAL),
        &[WaitAction::Grant(DIAL)],
    );

    let stop = wait.apply(WaitInput::Stop);

    assert_eq!(
        stop,
        [
            WaitAction::Remember(TripEvent::StoppedByUser),
            stop_path(DIAL),
            WaitAction::End(WaitEnd::StoppedByUser),
        ]
    );
    assert_eq!(wait.shown(), Some(WaitShown::Listening));
}

#[test]
fn a_connect_tap_lifts_the_pause_of_the_trip() {
    let paused = after(
        &remembered(),
        &[TripEvent::EndedOnVehicle, TripEvent::NeedsPerson],
    );
    let mut wait = VehicleWait::new(paused, around(Link::Working));

    let tap = wait.apply(connect_tap(vehicle()));

    assert_eq!(
        tap,
        [
            WaitAction::Remember(TripEvent::PersonActed(PersonAct::ConnectTap)),
            WaitAction::Start(LISTEN),
            WaitAction::Start(REMEMBERED),
            WaitAction::Start(DIAL),
        ]
    );
    assert!(!wait.memory().trip().dials_paused());
}

#[test]
fn a_connect_tap_on_another_vehicle_remembers_it_and_starts_once_the_old_paths_ended() {
    let mut wait = searching(remembered(), around(Link::Working), &every_path_started());

    step(
        &mut wait,
        connect_tap(other_vehicle()),
        &[stop_path(LISTEN), stop_path(REMEMBERED), stop_path(DIAL)],
    );
    assert_eq!(wait.memory(), &RememberedVehicle::new(other_vehicle()));
    step(&mut wait, stopped(LISTEN), &[WaitAction::Start(LISTEN)]);
    step(&mut wait, stopped(REMEMBERED), &[]);

    let last = wait.apply(stopped(DIAL));

    assert_eq!(last, [WaitAction::Start(DIAL)]);
}

#[test]
fn a_refused_wait_stops_every_path_keeps_the_memory_and_starts_again_at_the_next_sighting() {
    let mut wait = searching(remembered(), around(Link::Working), &every_path_started());
    let refusal = WaitRefusal::NearbyDevicesNotAllowed;

    step(
        &mut wait,
        WaitInput::Refused(refusal),
        &[
            stop_path(LISTEN),
            stop_path(REMEMBERED),
            stop_path(DIAL),
            WaitAction::CloseListenServer,
            WaitAction::End(WaitEnd::Refused(refusal)),
        ],
    );
    assert_eq!(wait.shown(), None);
    assert_eq!(wait.memory(), &remembered());
    for path in [LISTEN, REMEMBERED, DIAL] {
        step(&mut wait, stopped(path), &[]);
    }

    assert_eq!(wait.apply(WaitInput::WifiOn), every_path_started());
}

#[test]
fn a_refusal_also_stops_the_path_that_owns_the_vehicle() {
    let mut wait = searching(
        without_network(),
        around(Link::Working),
        &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
    );
    step(&mut wait, WaitInput::Answered(LISTEN), &[stop_path(DIAL)]);
    let refusal = WaitRefusal::AnotherConnectionActive;

    let refused = wait.apply(WaitInput::Refused(refusal));

    assert_eq!(
        refused,
        [
            stop_path(LISTEN),
            WaitAction::CloseListenServer,
            WaitAction::End(WaitEnd::Refused(refusal)),
        ]
    );
}

#[test]
fn a_refusal_leaves_a_projecting_vehicle_and_a_resting_wait_alone() {
    let mut wait = projecting(remembered());
    let mut resting = VehicleWait::new(remembered(), around(Link::Down));

    for wait in [&mut wait, &mut resting] {
        assert_eq!(
            wait.apply(WaitInput::Refused(WaitRefusal::AnotherConnectionActive)),
            []
        );
    }
    assert_eq!(wait.shown(), Some(WaitShown::Projecting));
    assert_eq!(resting.shown(), None);
}

#[test]
fn dial_waiting_in_vehicle_wifi_start_shows_step_three_and_lets_listen_win() {
    let mut wait = VehicleWait::new(without_network(), around(Link::Working));
    step(
        &mut wait,
        connect_tap(vehicle()),
        &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
    );
    step(
        &mut wait,
        WaitInput::Stage {
            path: DIAL,
            stage: WirelessStage::VehicleWifiStart,
        },
        &[],
    );
    assert_eq!(
        wait.shown(),
        Some(WaitShown::Connecting(WirelessStage::VehicleWifiStart))
    );

    step(&mut wait, WaitInput::Answered(LISTEN), &[stop_path(DIAL)]);
    step(&mut wait, stopped(DIAL), &[WaitAction::Grant(LISTEN)]);
}

#[test]
fn a_connect_tap_keeps_listen_open_and_surfaces_failure_when_dial_fails_while_link_is_near() {
    for link_state in [Link::Up, Link::Working] {
        for reason in [
            FailureReason::VehicleWifiNotStarted,
            FailureReason::ConnectionFailed,
            FailureReason::WifiNotJoined,
        ] {
            let mut wait = VehicleWait::new(without_network(), around(link_state));
            step(
                &mut wait,
                connect_tap(vehicle()),
                &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
            );
            step(
                &mut wait,
                WaitInput::Stage {
                    path: DIAL,
                    stage: WirelessStage::VehicleWifiStart,
                },
                &[],
            );
            step(&mut wait, failed(DIAL, reason), &[]);
            assert_eq!(
                wait.shown(),
                Some(WaitShown::ListeningAfterFailure {
                    reason,
                    stage: Some(WirelessStage::VehicleWifiStart),
                })
            );

            step(
                &mut wait,
                WaitInput::Stage {
                    path: LISTEN,
                    stage: WirelessStage::WifiDetails,
                },
                &[],
            );
            assert_eq!(
                wait.shown(),
                Some(WaitShown::Connecting(WirelessStage::WifiDetails))
            );
            step(
                &mut wait,
                WaitInput::Answered(LISTEN),
                &[WaitAction::Grant(LISTEN)],
            );
            step(
                &mut wait,
                ended(LISTEN, PathResult::Connected(network())),
                &[WaitAction::Connected(LISTEN)],
            );
            assert_eq!(wait.shown(), Some(WaitShown::Projecting));
        }
    }
}

#[test]
fn a_connect_tap_ends_with_failure_when_dial_fails_while_vehicle_link_is_not_connected() {
    for link_state in [Link::Down, Link::Unknown] {
        for reason in [
            FailureReason::VehicleWifiNotStarted,
            FailureReason::ConnectionFailed,
            FailureReason::WifiNotJoined,
        ] {
            let mut wait = VehicleWait::new(without_network(), around(link_state));
            step(
                &mut wait,
                connect_tap(vehicle()),
                &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
            );
            step(
                &mut wait,
                failed(DIAL, reason),
                &[WaitAction::End(WaitEnd::Failed(reason))],
            );
            assert_eq!(wait.shown(), None);
        }
    }
}

#[test]
fn a_connect_tap_waits_for_remaining_dial_paths_before_surfacing_failure() {
    let mut near = VehicleWait::new(remembered(), around(Link::Working));
    step(&mut near, connect_tap(vehicle()), &every_path_started());
    step(
        &mut near,
        WaitInput::Stage {
            path: DIAL,
            stage: WirelessStage::VehicleWifiStart,
        },
        &[],
    );
    step(
        &mut near,
        failed(DIAL, FailureReason::VehicleWifiNotStarted),
        &[],
    );
    assert_eq!(
        near.shown(),
        Some(WaitShown::Connecting(WirelessStage::Bluetooth))
    );
    step(
        &mut near,
        failed(REMEMBERED, FailureReason::WifiNotJoined),
        &[],
    );
    assert_eq!(
        near.shown(),
        Some(WaitShown::ListeningAfterFailure {
            reason: FailureReason::VehicleWifiNotStarted,
            stage: Some(WirelessStage::VehicleWifiStart),
        })
    );

    let mut away = VehicleWait::new(remembered(), around(Link::Down));
    step(&mut away, connect_tap(vehicle()), &every_path_started());
    step(
        &mut away,
        failed(DIAL, FailureReason::VehicleWifiNotStarted),
        &[],
    );
    step(
        &mut away,
        failed(REMEMBERED, FailureReason::WifiNotJoined),
        &[WaitAction::End(WaitEnd::Failed(
            FailureReason::VehicleWifiNotStarted,
        ))],
    );
    assert_eq!(away.shown(), None);
}

#[test]
fn a_connect_tap_restarts_listen_and_surfaces_failure_when_owned_path_fails_while_link_is_near() {
    for reason in [
        FailureReason::WifiNotJoined,
        FailureReason::ConnectionFailed,
        FailureReason::VehicleWifiNotStarted,
    ] {
        let mut wait = VehicleWait::new(without_network(), around(Link::Working));
        step(
            &mut wait,
            connect_tap(vehicle()),
            &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
        );
        step(
            &mut wait,
            WaitInput::Stage {
                path: DIAL,
                stage: WirelessStage::WifiJoin,
            },
            &[],
        );
        step(
            &mut wait,
            WaitInput::Answered(DIAL),
            &[WaitAction::Grant(DIAL)],
        );

        step(&mut wait, failed(DIAL, reason), &[]);
        assert_eq!(
            wait.shown(),
            Some(WaitShown::ListeningAfterFailure {
                reason,
                stage: Some(WirelessStage::WifiJoin),
            })
        );
    }
}

#[test]
fn a_connect_tap_ends_when_owned_path_fails_while_link_is_not_connected() {
    for link_state in [Link::Down, Link::Unknown] {
        for reason in [
            FailureReason::WifiNotJoined,
            FailureReason::ConnectionFailed,
            FailureReason::VehicleWifiNotStarted,
        ] {
            let mut wait = VehicleWait::new(without_network(), around(link_state));
            step(
                &mut wait,
                connect_tap(vehicle()),
                &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
            );
            step(
                &mut wait,
                WaitInput::Answered(DIAL),
                &[WaitAction::Grant(DIAL)],
            );

            step(
                &mut wait,
                failed(DIAL, reason),
                &[WaitAction::End(WaitEnd::Failed(reason))],
            );
            assert_eq!(wait.shown(), None);
        }
    }
}

#[test]
fn a_manual_connect_surfaces_connection_failed_when_the_link_drops() {
    let mut wait = VehicleWait::new(without_network(), around(Link::Working));
    step(
        &mut wait,
        connect_tap(vehicle()),
        &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
    );

    step(
        &mut wait,
        link(Link::Down),
        &[
            stop_path(DIAL),
            WaitAction::End(WaitEnd::Failed(FailureReason::ConnectionFailed)),
        ],
    );
    assert_eq!(wait.shown(), None);
}

#[test]
fn a_manual_connect_surfaces_connection_failed_when_background_start_is_refused() {
    let mut manual = VehicleWait::new(without_network(), around(Link::Working));
    step(
        &mut manual,
        connect_tap(vehicle()),
        &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
    );
    step(
        &mut manual,
        WaitInput::Refused(WaitRefusal::BackgroundStartNotAllowed),
        &[
            stop_path(DIAL),
            WaitAction::End(WaitEnd::Failed(FailureReason::ConnectionFailed)),
        ],
    );

    let mut passive = searching(
        without_network(),
        around(Link::Working),
        &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
    );
    step(
        &mut passive,
        WaitInput::Refused(WaitRefusal::BackgroundStartNotAllowed),
        &[
            stop_path(DIAL),
            WaitAction::End(WaitEnd::Refused(WaitRefusal::BackgroundStartNotAllowed)),
        ],
    );
}

#[test]
fn a_manual_connect_restarts_listen_when_accepted_listen_fails_while_dial_is_running() {
    let mut wait = VehicleWait::new(without_network(), around(Link::Working));
    step(
        &mut wait,
        connect_tap(vehicle()),
        &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
    );
    step(
        &mut wait,
        WaitInput::Stage {
            path: LISTEN,
            stage: WirelessStage::WifiDetails,
        },
        &[],
    );

    step(
        &mut wait,
        failed(LISTEN, FailureReason::ConnectionFailed),
        &[WaitAction::Start(LISTEN)],
    );
    assert_eq!(
        wait.shown(),
        Some(WaitShown::Connecting(WirelessStage::Bluetooth))
    );
}

#[test]
fn a_manual_connect_keeps_going_when_dial_fails_while_listen_already_accepted_the_vehicle() {
    let mut wait = VehicleWait::new(without_network(), around(Link::Working));
    step(
        &mut wait,
        connect_tap(vehicle()),
        &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
    );
    step(
        &mut wait,
        WaitInput::Stage {
            path: LISTEN,
            stage: WirelessStage::WifiDetails,
        },
        &[],
    );

    step(
        &mut wait,
        failed(DIAL, FailureReason::VehicleWifiNotStarted),
        &[],
    );
    assert_eq!(
        wait.shown(),
        Some(WaitShown::Connecting(WirelessStage::WifiDetails))
    );
    step(
        &mut wait,
        WaitInput::Answered(LISTEN),
        &[WaitAction::Grant(LISTEN)],
    );
}

#[test]
fn a_manual_connect_prefers_dial_failure_and_keeps_remembered_wifi_failure_when_dial_stops() {
    let mut prefer_dial = VehicleWait::new(remembered(), around(Link::Working));
    step(
        &mut prefer_dial,
        connect_tap(vehicle()),
        &every_path_started(),
    );
    step(
        &mut prefer_dial,
        failed(REMEMBERED, FailureReason::WifiNotJoined),
        &[],
    );
    step(
        &mut prefer_dial,
        failed(DIAL, FailureReason::VehicleWifiNotStarted),
        &[],
    );
    assert_eq!(
        prefer_dial.shown(),
        Some(WaitShown::ListeningAfterFailure {
            reason: FailureReason::VehicleWifiNotStarted,
            stage: None,
        })
    );

    let mut fallback_remembered = VehicleWait::new(remembered(), around(Link::Working));
    step(
        &mut fallback_remembered,
        connect_tap(vehicle()),
        &every_path_started(),
    );
    step(
        &mut fallback_remembered,
        failed(REMEMBERED, FailureReason::WifiNotJoined),
        &[],
    );
    step(&mut fallback_remembered, stopped(DIAL), &[]);
    assert_eq!(
        fallback_remembered.shown(),
        Some(WaitShown::ListeningAfterFailure {
            reason: FailureReason::WifiNotJoined,
            stage: None,
        })
    );
}

#[test]
fn hands_free_connecting_leaves_a_talking_dial_alone_once_bootstrap_is_heard() {
    let mut wait = searching(
        without_network(),
        around(Link::Working),
        &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
    );
    step(
        &mut wait,
        WaitInput::Stage {
            path: DIAL,
            stage: WirelessStage::WifiDetails,
        },
        &[],
    );
    step(&mut wait, WaitInput::BootstrapHeard(DIAL), &[]);

    let hands_free = wait.apply(audio_connected(AudioProfile::HandsFree));

    assert_eq!(hands_free, [WaitAction::Remember(TripEvent::LinkUp)]);
}

#[test]
fn a_manual_connect_surfaces_the_accepted_listen_failure_when_it_later_fails() {
    let mut near = VehicleWait::new(without_network(), around(Link::Working));
    step(
        &mut near,
        connect_tap(vehicle()),
        &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
    );
    step(
        &mut near,
        WaitInput::Stage {
            path: LISTEN,
            stage: WirelessStage::WifiDetails,
        },
        &[],
    );
    step(
        &mut near,
        failed(DIAL, FailureReason::VehicleWifiNotStarted),
        &[],
    );

    step(
        &mut near,
        failed(LISTEN, FailureReason::ConnectionFailed),
        &[WaitAction::Start(LISTEN)],
    );
    assert_eq!(
        near.shown(),
        Some(WaitShown::ListeningAfterFailure {
            reason: FailureReason::ConnectionFailed,
            stage: Some(WirelessStage::WifiDetails),
        })
    );

    let mut away = VehicleWait::new(without_network(), around(Link::Down));
    step(
        &mut away,
        connect_tap(vehicle()),
        &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
    );
    step(
        &mut away,
        WaitInput::Stage {
            path: LISTEN,
            stage: WirelessStage::WifiDetails,
        },
        &[],
    );
    step(
        &mut away,
        failed(DIAL, FailureReason::VehicleWifiNotStarted),
        &[],
    );
    step(
        &mut away,
        failed(LISTEN, FailureReason::ConnectionFailed),
        &[WaitAction::End(WaitEnd::Failed(
            FailureReason::ConnectionFailed,
        ))],
    );
    assert_eq!(away.shown(), None);
}

#[test]
fn a_manual_connect_gives_way_from_a_silent_remembered_endpoint_to_the_held_dial_and_surfaces_its_failure()
 {
    let mut wait = VehicleWait::new(short_links(), around(Link::Working));
    step(
        &mut wait,
        connect_tap(vehicle()),
        &[
            WaitAction::Start(LISTEN),
            WaitAction::Start(REMEMBERED),
            WaitAction::Held {
                path: DIAL,
                hold: Hold::ShortLinks,
            },
        ],
    );
    step(
        &mut wait,
        WaitInput::Stage {
            path: REMEMBERED,
            stage: WirelessStage::Projection,
        },
        &[],
    );
    step(
        &mut wait,
        WaitInput::WifiOn,
        &[handover_wifi(DIAL), WaitAction::Start(DIAL)],
    );
    step(&mut wait, stopped(REMEMBERED), &[]);

    step(
        &mut wait,
        failed(DIAL, FailureReason::VehicleWifiNotStarted),
        &[],
    );
    assert_eq!(
        wait.shown(),
        Some(WaitShown::ListeningAfterFailure {
            reason: FailureReason::VehicleWifiNotStarted,
            stage: None,
        })
    );
}

#[test]
fn link_down_after_listening_with_failure_ends_as_vehicle_gone_and_next_link_up_restarts_listen() {
    let mut wait = VehicleWait::new(without_network(), around(Link::Unknown));
    step(
        &mut wait,
        connect_tap(vehicle()),
        &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
    );
    step(
        &mut wait,
        link(Link::Up),
        &[WaitAction::Remember(TripEvent::LinkUp)],
    );
    step(&mut wait, link(Link::Working), &[]);
    step(
        &mut wait,
        failed(DIAL, FailureReason::ConnectionFailed),
        &[],
    );
    assert_eq!(
        wait.shown(),
        Some(WaitShown::ListeningAfterFailure {
            reason: FailureReason::ConnectionFailed,
            stage: None,
        })
    );

    step(
        &mut wait,
        link(Link::Down),
        &[
            WaitAction::Remember(TripEvent::LinkDown),
            WaitAction::End(WaitEnd::VehicleGone),
        ],
    );
    assert_eq!(wait.shown(), None);

    let up_again = wait.apply(link(Link::Up));
    assert_eq!(
        up_again,
        [
            WaitAction::Remember(TripEvent::LinkUp),
            WaitAction::Held {
                path: DIAL,
                hold: Hold::LinkNotEncrypted,
            },
        ]
    );
}

#[test]
fn listen_restarts_after_accepting_and_updates_listening_failure_in_searching_and_owned() {
    let mut wait = VehicleWait::new(without_network(), around(Link::Working));
    step(
        &mut wait,
        connect_tap(vehicle()),
        &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
    );
    step(
        &mut wait,
        failed(DIAL, FailureReason::ConnectionFailed),
        &[],
    );
    assert_eq!(
        wait.shown(),
        Some(WaitShown::ListeningAfterFailure {
            reason: FailureReason::ConnectionFailed,
            stage: None,
        })
    );

    step(
        &mut wait,
        WaitInput::Stage {
            path: LISTEN,
            stage: WirelessStage::WifiDetails,
        },
        &[],
    );
    assert_eq!(
        wait.shown(),
        Some(WaitShown::Connecting(WirelessStage::WifiDetails))
    );
    step(
        &mut wait,
        failed(LISTEN, FailureReason::WifiNotJoined),
        &[WaitAction::Start(LISTEN)],
    );
    assert_eq!(
        wait.shown(),
        Some(WaitShown::ListeningAfterFailure {
            reason: FailureReason::WifiNotJoined,
            stage: Some(WirelessStage::WifiDetails),
        })
    );

    step(
        &mut wait,
        WaitInput::Stage {
            path: LISTEN,
            stage: WirelessStage::WifiDetails,
        },
        &[],
    );
    step(
        &mut wait,
        WaitInput::Answered(LISTEN),
        &[WaitAction::Grant(LISTEN)],
    );
    step(
        &mut wait,
        WaitInput::Stage {
            path: LISTEN,
            stage: WirelessStage::WifiJoin,
        },
        &[],
    );
    step(
        &mut wait,
        failed(LISTEN, FailureReason::VehicleWifiNotStarted),
        &[WaitAction::Start(LISTEN)],
    );
    assert_eq!(
        wait.shown(),
        Some(WaitShown::ListeningAfterFailure {
            reason: FailureReason::VehicleWifiNotStarted,
            stage: Some(WirelessStage::WifiJoin),
        })
    );

    let mut passive = searching(
        without_network(),
        around(Link::Up),
        &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
    );
    step(
        &mut passive,
        failed(DIAL, FailureReason::ConnectionFailed),
        &[],
    );
    step(
        &mut passive,
        WaitInput::Stage {
            path: LISTEN,
            stage: WirelessStage::WifiDetails,
        },
        &[],
    );
    step(
        &mut passive,
        failed(LISTEN, FailureReason::ConnectionFailed),
        &[WaitAction::Start(LISTEN)],
    );
    assert_eq!(passive.shown(), Some(WaitShown::Listening));
}

#[test]
fn background_dial_redial_updates_listening_failure_on_failure_and_keeps_it_on_clean_stop() {
    let mut wait = VehicleWait::new(without_network(), around(Link::Working));
    step(
        &mut wait,
        connect_tap(vehicle()),
        &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
    );
    step(
        &mut wait,
        failed(DIAL, FailureReason::ConnectionFailed),
        &[],
    );

    step(
        &mut wait,
        audio_connected(AudioProfile::HandsFree),
        &[
            WaitAction::Remember(TripEvent::LinkUp),
            WaitAction::Start(DIAL),
        ],
    );
    step(
        &mut wait,
        WaitInput::Stage {
            path: DIAL,
            stage: WirelessStage::WifiJoin,
        },
        &[],
    );
    step(&mut wait, failed(DIAL, FailureReason::WifiNotJoined), &[]);
    assert_eq!(
        wait.shown(),
        Some(WaitShown::ListeningAfterFailure {
            reason: FailureReason::WifiNotJoined,
            stage: Some(WirelessStage::WifiJoin),
        })
    );

    step(&mut wait, WaitInput::WifiOn, &[WaitAction::Start(DIAL)]);
    step(&mut wait, stopped(DIAL), &[]);
    assert_eq!(
        wait.shown(),
        Some(WaitShown::ListeningAfterFailure {
            reason: FailureReason::WifiNotJoined,
            stage: Some(WirelessStage::WifiJoin),
        })
    );

    step(
        &mut wait,
        connect_tap(vehicle()),
        &[WaitAction::Start(DIAL)],
    );
    assert_eq!(
        wait.shown(),
        Some(WaitShown::Connecting(WirelessStage::Bluetooth))
    );
    step(&mut wait, stopped(DIAL), &[]);
    assert_eq!(wait.shown(), Some(WaitShown::Listening));
}

#[test]
fn listen_does_not_restart_when_failing_before_accepting_a_vehicle() {
    let mut unstarted = searching(
        without_network(),
        around(Link::Working),
        &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
    );
    step(
        &mut unstarted,
        failed(LISTEN, FailureReason::ConnectionFailed),
        &[],
    );

    let mut at_bluetooth = searching(
        without_network(),
        around(Link::Working),
        &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
    );
    step(
        &mut at_bluetooth,
        WaitInput::Stage {
            path: LISTEN,
            stage: WirelessStage::Bluetooth,
        },
        &[],
    );
    step(
        &mut at_bluetooth,
        failed(LISTEN, FailureReason::ConnectionFailed),
        &[],
    );
}

#[test]
fn successful_projection_clears_prior_listening_failure() {
    let mut wait = VehicleWait::new(without_network(), around(Link::Working));
    step(
        &mut wait,
        connect_tap(vehicle()),
        &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
    );
    step(
        &mut wait,
        failed(DIAL, FailureReason::ConnectionFailed),
        &[],
    );
    assert_eq!(
        wait.shown(),
        Some(WaitShown::ListeningAfterFailure {
            reason: FailureReason::ConnectionFailed,
            stage: None,
        })
    );

    step(
        &mut wait,
        WaitInput::Stage {
            path: LISTEN,
            stage: WirelessStage::WifiDetails,
        },
        &[],
    );
    step(
        &mut wait,
        WaitInput::Answered(LISTEN),
        &[WaitAction::Grant(LISTEN)],
    );
    step(
        &mut wait,
        ended(LISTEN, PathResult::Connected(network())),
        &[WaitAction::Connected(LISTEN)],
    );
    assert_eq!(wait.shown(), Some(WaitShown::Projecting));

    step(
        &mut wait,
        WaitInput::ProjectionEnded(ProjectionEnd::Lost),
        &[WaitAction::Start(LISTEN)],
    );
    assert_eq!(wait.shown(), Some(WaitShown::Listening));
}

#[test]
fn an_accepted_listen_failure_before_dial_fails_still_surfaces_listen_failure_and_stage() {
    let mut wait = VehicleWait::new(without_network(), around(Link::Working));
    step(
        &mut wait,
        connect_tap(vehicle()),
        &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
    );
    step(
        &mut wait,
        WaitInput::Stage {
            path: LISTEN,
            stage: WirelessStage::WifiDetails,
        },
        &[],
    );
    step(
        &mut wait,
        failed(LISTEN, FailureReason::ConnectionFailed),
        &[WaitAction::Start(LISTEN)],
    );
    step(
        &mut wait,
        failed(DIAL, FailureReason::VehicleWifiNotStarted),
        &[],
    );
    assert_eq!(
        wait.shown(),
        Some(WaitShown::ListeningAfterFailure {
            reason: FailureReason::ConnectionFailed,
            stage: Some(WirelessStage::WifiDetails),
        })
    );
}

#[test]
fn link_down_and_bluetooth_off_clear_stale_changing_audio_before_the_next_dial() {
    let mut after_link_down = searching(
        without_network(),
        around(Link::Working),
        &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
    );
    step(
        &mut after_link_down,
        WaitInput::Audio {
            vehicle: vehicle().address,
            audio: Audio::Changing,
        },
        &[],
    );
    step(
        &mut after_link_down,
        link(Link::Down),
        &[stop_path(DIAL), WaitAction::End(WaitEnd::VehicleGone)],
    );
    step(&mut after_link_down, stopped(DIAL), &[]);
    step(
        &mut after_link_down,
        link(Link::Working),
        &[
            WaitAction::Remember(TripEvent::LinkUp),
            WaitAction::Start(DIAL),
        ],
    );

    let mut after_bt_off = searching(
        without_network(),
        around(Link::Working),
        &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
    );
    step(
        &mut after_bt_off,
        WaitInput::Audio {
            vehicle: vehicle().address,
            audio: Audio::Changing,
        },
        &[],
    );
    step(
        &mut after_bt_off,
        WaitInput::BluetoothOff,
        &[
            stop_path(LISTEN),
            stop_path(DIAL),
            WaitAction::CloseListenServer,
            WaitAction::End(WaitEnd::BluetoothOff),
        ],
    );
    step(&mut after_bt_off, stopped(LISTEN), &[]);
    step(&mut after_bt_off, stopped(DIAL), &[]);
    step(
        &mut after_bt_off,
        link(Link::Working),
        &[
            WaitAction::Remember(TripEvent::LinkUp),
            WaitAction::Start(LISTEN),
            WaitAction::Start(DIAL),
        ],
    );
}

#[test]
fn switching_vehicle_on_connect_tap_uses_known_link_and_audio_state() {
    let mut wait = searching(remembered(), around(Link::Working), &every_path_started());
    step(
        &mut wait,
        connect_tap_with(other_vehicle(), Link::Working, Audio::Changing),
        &[stop_path(LISTEN), stop_path(REMEMBERED), stop_path(DIAL)],
    );
    step(&mut wait, stopped(LISTEN), &[WaitAction::Start(LISTEN)]);
    step(&mut wait, stopped(REMEMBERED), &[]);
    step(
        &mut wait,
        stopped(DIAL),
        &[WaitAction::Held {
            path: DIAL,
            hold: Hold::AudioChanging,
        }],
    );

    step(
        &mut wait,
        WaitInput::Audio {
            vehicle: other_vehicle().address,
            audio: Audio::Settled,
        },
        &[WaitAction::Start(DIAL)],
    );
    step(
        &mut wait,
        failed(DIAL, FailureReason::ConnectionFailed),
        &[],
    );
    assert_eq!(
        wait.shown(),
        Some(WaitShown::ListeningAfterFailure {
            reason: FailureReason::ConnectionFailed,
            stage: None,
        })
    );
}

#[test]
fn stopping_the_last_dial_path_cleanly_clears_connect_tap() {
    let surroundings = Surroundings {
        usb: UsbCable::Vehicle(VehicleApproval::Needed),
        ..around(Link::Working)
    };
    let mut wait = VehicleWait::new(without_network(), surroundings);
    step(
        &mut wait,
        connect_tap(vehicle()),
        &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
    );

    step(&mut wait, stopped(DIAL), &[]);
    assert_eq!(wait.shown(), Some(WaitShown::Listening));

    step(
        &mut wait,
        WaitInput::WifiOn,
        &[WaitAction::Held {
            path: DIAL,
            hold: Hold::UsbAttached,
        }],
    );
    step(
        &mut wait,
        link(Link::Down),
        &[WaitAction::End(WaitEnd::VehicleGone)],
    );
}

#[test]
fn an_already_connected_audio_profile_listens_without_dialling_until_connect_is_tapped() {
    let mut wait = VehicleWait::new(remembered(), around(Link::Unknown));

    step(
        &mut wait,
        audio_present(vehicle().address, AudioProfile::HandsFree),
        &[WaitAction::Start(LISTEN)],
    );
    assert_eq!(wait.shown(), Some(WaitShown::Listening));

    step(
        &mut wait,
        audio_present(vehicle().address, AudioProfile::HandsFree),
        &[],
    );
    assert_eq!(wait.shown(), Some(WaitShown::Listening));

    step(
        &mut wait,
        connect_tap(vehicle()),
        &[WaitAction::Start(REMEMBERED), WaitAction::Start(DIAL)],
    );
    assert_eq!(
        wait.shown(),
        Some(WaitShown::Connecting(WirelessStage::Bluetooth))
    );
}

#[test]
fn an_already_connected_audio_profile_keeps_listening_after_a_user_stop() {
    let stopped_memory = after(&remembered(), &[TripEvent::StoppedByUser]);
    let mut wait = VehicleWait::new(stopped_memory, around(Link::Unknown));

    step(
        &mut wait,
        audio_present(vehicle().address, AudioProfile::HandsFree),
        &[WaitAction::Start(LISTEN)],
    );
    assert_eq!(wait.shown(), Some(WaitShown::Listening));
}

#[test]
fn an_already_connected_audio_profile_ends_cleanly_when_the_link_goes_down() {
    let mut wait = VehicleWait::new(remembered(), around(Link::Unknown));
    step(
        &mut wait,
        audio_present(vehicle().address, AudioProfile::HandsFree),
        &[WaitAction::Start(LISTEN)],
    );

    step(
        &mut wait,
        link(Link::Down),
        &[WaitAction::End(WaitEnd::VehicleGone)],
    );
    assert_eq!(wait.memory().short_links().in_a_row(), 0);
    assert_eq!(wait.shown(), None);
}

#[test]
fn listen_only_search_ends_when_listen_fails_before_accepting_a_vehicle() {
    for stage in [None, Some(WirelessStage::Bluetooth)] {
        let mut wait = VehicleWait::new(remembered(), around(Link::Unknown));
        step(
            &mut wait,
            audio_present(vehicle().address, AudioProfile::HandsFree),
            &[WaitAction::Start(LISTEN)],
        );
        if let Some(stage) = stage {
            step(
                &mut wait,
                WaitInput::Stage {
                    path: LISTEN,
                    stage,
                },
                &[],
            );
        }

        step(
            &mut wait,
            failed(LISTEN, FailureReason::ConnectionFailed),
            &[WaitAction::End(WaitEnd::Failed(
                FailureReason::ConnectionFailed,
            ))],
        );
        assert_eq!(wait.shown(), None);
    }
}

#[test]
fn an_already_connected_audio_profile_for_another_vehicle_is_ignored() {
    let mut wait = VehicleWait::new(remembered(), around(Link::Unknown));

    step(
        &mut wait,
        audio_present(other_vehicle().address, AudioProfile::HandsFree),
        &[],
    );
    assert_eq!(wait.shown(), None);
}

#[test]
fn listen_failing_while_dials_are_paused_ends_the_wait() {
    let paused = after(
        &remembered(),
        &[TripEvent::LinkUp, TripEvent::EndedOnVehicle],
    );
    let mut wait = searching(
        paused,
        around(Link::Working),
        &[
            WaitAction::Start(LISTEN),
            WaitAction::Held {
                path: REMEMBERED,
                hold: Hold::DialsPaused,
            },
            WaitAction::Held {
                path: DIAL,
                hold: Hold::DialsPaused,
            },
        ],
    );
    step(
        &mut wait,
        WaitInput::Stage {
            path: LISTEN,
            stage: WirelessStage::Bluetooth,
        },
        &[],
    );

    step(
        &mut wait,
        failed(LISTEN, FailureReason::ConnectionFailed),
        &[WaitAction::End(WaitEnd::Failed(
            FailureReason::ConnectionFailed,
        ))],
    );
    assert_eq!(wait.shown(), None);
}

#[test]
fn an_already_connected_audio_profile_starts_dialling_on_a_later_live_audio_profile() {
    let mut wait = VehicleWait::new(remembered(), around(Link::Unknown));
    step(
        &mut wait,
        audio_present(vehicle().address, AudioProfile::HandsFree),
        &[WaitAction::Start(LISTEN)],
    );

    step(
        &mut wait,
        audio_connected(AudioProfile::HandsFree),
        &[
            WaitAction::Remember(TripEvent::LinkUp),
            WaitAction::Start(REMEMBERED),
            WaitAction::Start(DIAL),
        ],
    );
}

#[test]
fn an_already_connected_audio_profile_restarts_listen_after_an_accepted_listen_failure() {
    let mut wait = VehicleWait::new(remembered(), around(Link::Unknown));
    step(
        &mut wait,
        audio_present(vehicle().address, AudioProfile::HandsFree),
        &[WaitAction::Start(LISTEN)],
    );
    step(
        &mut wait,
        WaitInput::Stage {
            path: LISTEN,
            stage: WirelessStage::WifiDetails,
        },
        &[],
    );

    step(
        &mut wait,
        failed(LISTEN, FailureReason::ConnectionFailed),
        &[WaitAction::Start(LISTEN)],
    );
    assert_eq!(wait.shown(), Some(WaitShown::Listening));
}

#[test]
fn projection_already_started_keeps_listening_and_redials_on_next_bluetooth_event() {
    let mut wait = VehicleWait::new(without_network(), around(Link::Working));
    step(
        &mut wait,
        connect_tap(vehicle()),
        &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
    );
    step(
        &mut wait,
        WaitInput::Stage {
            path: DIAL,
            stage: WirelessStage::WifiDetails,
        },
        &[],
    );
    step(
        &mut wait,
        failed(DIAL, FailureReason::ProjectionAlreadyStarted),
        &[],
    );
    assert_eq!(
        wait.shown(),
        Some(WaitShown::ListeningAfterFailure {
            reason: FailureReason::ProjectionAlreadyStarted,
            stage: Some(WirelessStage::WifiDetails),
        })
    );

    let re_dial = wait.apply(audio_connected(AudioProfile::HandsFree));
    assert_eq!(
        re_dial,
        [
            WaitAction::Remember(TripEvent::LinkUp),
            WaitAction::Start(DIAL),
        ]
    );
}

#[test]
fn link_up_followed_by_connecting_audio_holds_dial_across_encryption_until_audio_settles() {
    let mut wait = VehicleWait::new(without_network(), around(Link::Down));
    step(
        &mut wait,
        link(Link::Up),
        &[
            WaitAction::Remember(TripEvent::LinkUp),
            WaitAction::Start(LISTEN),
            WaitAction::Held {
                path: DIAL,
                hold: Hold::LinkNotEncrypted,
            },
        ],
    );
    step(
        &mut wait,
        WaitInput::Audio {
            vehicle: vehicle().address,
            audio: Audio::Changing,
        },
        &[WaitAction::Held {
            path: DIAL,
            hold: Hold::AudioChanging,
        }],
    );
    step(&mut wait, link(Link::Working), &[]);
    step(
        &mut wait,
        WaitInput::Audio {
            vehicle: vehicle().address,
            audio: Audio::Settled,
        },
        &[WaitAction::Start(DIAL)],
    );
}

#[test]
fn wifi_handover_is_emitted_for_claiming_bluetooth_path_and_give_way_but_never_for_stop_usb_or_other_vehicle()
 {
    let mut listen_wait = searching(remembered(), around(Link::Working), &every_path_started());
    step(
        &mut listen_wait,
        WaitInput::Answered(LISTEN),
        &[handover_wifi(LISTEN), stop_path(DIAL)],
    );

    let mut dial_wait = searching(remembered(), around(Link::Working), &every_path_started());
    step(
        &mut dial_wait,
        WaitInput::Answered(DIAL),
        &[handover_wifi(DIAL)],
    );
    step(
        &mut dial_wait,
        WaitInput::Stop,
        &[
            WaitAction::Remember(TripEvent::StoppedByUser),
            stop_path(DIAL),
            WaitAction::End(WaitEnd::StoppedByUser),
        ],
    );

    let mut give_way_wait = VehicleWait::new(short_links(), around(Link::Working));
    step(
        &mut give_way_wait,
        connect_tap(vehicle()),
        &[
            WaitAction::Start(LISTEN),
            WaitAction::Start(REMEMBERED),
            WaitAction::Held {
                path: DIAL,
                hold: Hold::ShortLinks,
            },
        ],
    );
    step(
        &mut give_way_wait,
        WaitInput::Stage {
            path: REMEMBERED,
            stage: WirelessStage::Projection,
        },
        &[],
    );
    step(
        &mut give_way_wait,
        WaitInput::WifiOn,
        &[handover_wifi(DIAL), WaitAction::Start(DIAL)],
    );

    let mut usb_owned = owned_by(REMEMBERED);
    step(
        &mut usb_owned,
        WaitInput::Usb(UsbCable::Vehicle(VehicleApproval::Needed)),
        &[stop_path(REMEMBERED)],
    );

    let mut other_tap = owned_by(REMEMBERED);
    step(
        &mut other_tap,
        connect_tap(other_vehicle()),
        &[
            stop_path(LISTEN),
            stop_path(REMEMBERED),
            WaitAction::Start(DIAL),
        ],
    );
}

#[test]
fn car_initiated_connection_over_listen_is_accepted_after_stopped_by_user() {
    let mut wait = searching(remembered(), around(Link::Working), &every_path_started());
    step(
        &mut wait,
        WaitInput::Stop,
        &[
            WaitAction::Remember(TripEvent::StoppedByUser),
            stop_path(REMEMBERED),
            stop_path(DIAL),
            WaitAction::End(WaitEnd::StoppedByUser),
        ],
    );
    step(&mut wait, stopped(REMEMBERED), &[]);
    step(&mut wait, stopped(DIAL), &[]);
    assert!(wait.memory().trip().stopped_by_user());
    assert_eq!(wait.shown(), Some(WaitShown::Listening));

    step(
        &mut wait,
        WaitInput::Stage {
            path: LISTEN,
            stage: WirelessStage::WifiDetails,
        },
        &[],
    );
    step(
        &mut wait,
        WaitInput::Answered(LISTEN),
        &[WaitAction::Grant(LISTEN)],
    );
    step(
        &mut wait,
        ended(LISTEN, PathResult::Connected(network())),
        &[WaitAction::Connected(LISTEN)],
    );
    assert!(!wait.memory().trip().stopped_by_user());
    assert_eq!(wait.shown(), Some(WaitShown::Projecting));
}

#[test]
fn app_opened_rearms_parked_dial_when_not_stopped_by_user() {
    let mut wait = searching(
        without_network(),
        around(Link::Working),
        &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
    );
    step(
        &mut wait,
        failed(DIAL, FailureReason::ConnectionFailed),
        &[],
    );
    assert_eq!(wait.shown(), Some(WaitShown::Listening));

    step(&mut wait, WaitInput::AppOpened, &[WaitAction::Start(DIAL)]);
    assert_eq!(
        wait.shown(),
        Some(WaitShown::Connecting(WirelessStage::Bluetooth))
    );
}

#[test]
fn remembered_wifi_projection_refused_requires_two_searches() {
    let mut wait = searching(remembered(), around(Link::Working), &every_path_started());
    step(
        &mut wait,
        WaitInput::Stage {
            path: REMEMBERED,
            stage: WirelessStage::Projection,
        },
        &[],
    );
    step(
        &mut wait,
        ended(REMEMBERED, PathResult::ProjectionRefused),
        &[],
    );
    step(
        &mut wait,
        WaitInput::Answered(DIAL),
        &[WaitAction::Grant(DIAL)],
    );
    step(
        &mut wait,
        ended(DIAL, PathResult::Connected(network())),
        &[WaitAction::Connected(DIAL)],
    );
    assert!(!wait.memory().requires_bluetooth_bootstrap());

    step(
        &mut wait,
        WaitInput::ProjectionEnded(ProjectionEnd::Lost),
        &[],
    );
    step(
        &mut wait,
        WaitInput::WifiOn,
        &[WaitAction::Start(REMEMBERED), WaitAction::Start(DIAL)],
    );
    step(
        &mut wait,
        WaitInput::Stage {
            path: REMEMBERED,
            stage: WirelessStage::Projection,
        },
        &[],
    );
    step(
        &mut wait,
        ended(REMEMBERED, PathResult::ProjectionRefused),
        &[],
    );
    step(
        &mut wait,
        WaitInput::Answered(DIAL),
        &[WaitAction::Grant(DIAL)],
    );
    step(
        &mut wait,
        ended(DIAL, PathResult::Connected(network())),
        &[WaitAction::Connected(DIAL)],
    );
    assert!(wait.memory().requires_bluetooth_bootstrap());

    let persisted = wait.memory().clone();
    let mut next_wait = VehicleWait::new(persisted, around(Link::Working));
    step(
        &mut next_wait,
        WaitInput::WifiOn,
        &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
    );
}

#[test]
fn remembered_wifi_success_resets_projection_refused_count() {
    let mut reset_wait = searching(remembered(), around(Link::Working), &every_path_started());
    step(
        &mut reset_wait,
        ended(REMEMBERED, PathResult::ProjectionRefused),
        &[],
    );
    step(
        &mut reset_wait,
        WaitInput::Answered(DIAL),
        &[WaitAction::Grant(DIAL)],
    );
    step(
        &mut reset_wait,
        ended(DIAL, PathResult::Connected(network())),
        &[WaitAction::Connected(DIAL)],
    );
    assert!(!reset_wait.memory().requires_bluetooth_bootstrap());
    step(
        &mut reset_wait,
        WaitInput::ProjectionEnded(ProjectionEnd::Lost),
        &[],
    );
    step(
        &mut reset_wait,
        WaitInput::WifiOn,
        &[WaitAction::Start(REMEMBERED), WaitAction::Start(DIAL)],
    );
    step(
        &mut reset_wait,
        WaitInput::Answered(REMEMBERED),
        &[stop_path(DIAL)],
    );
    step(
        &mut reset_wait,
        stopped(DIAL),
        &[WaitAction::Grant(REMEMBERED)],
    );
    step(
        &mut reset_wait,
        ended(REMEMBERED, PathResult::Connected(network())),
        &[WaitAction::Connected(REMEMBERED)],
    );
    step(
        &mut reset_wait,
        WaitInput::ProjectionEnded(ProjectionEnd::Lost),
        &[],
    );
    step(
        &mut reset_wait,
        WaitInput::WifiOn,
        &[WaitAction::Start(REMEMBERED), WaitAction::Start(DIAL)],
    );
    step(
        &mut reset_wait,
        ended(REMEMBERED, PathResult::ProjectionRefused),
        &[],
    );
    step(
        &mut reset_wait,
        WaitInput::Answered(DIAL),
        &[WaitAction::Grant(DIAL)],
    );
    step(
        &mut reset_wait,
        ended(DIAL, PathResult::Connected(network())),
        &[WaitAction::Connected(DIAL)],
    );
    assert!(!reset_wait.memory().requires_bluetooth_bootstrap());
}

#[test]
fn connect_tap_restarts_silent_dial_while_app_opened_leaves_it_alone() {
    let mut wait = searching(
        without_network(),
        around(Link::Working),
        &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
    );
    step(
        &mut wait,
        WaitInput::Stage {
            path: DIAL,
            stage: WirelessStage::WifiDetails,
        },
        &[],
    );

    step(&mut wait, WaitInput::AppOpened, &[]);
    step(&mut wait, connect_tap(vehicle()), &[stop_path(DIAL)]);
    step(&mut wait, stopped(DIAL), &[WaitAction::Start(DIAL)]);
}

#[test]
fn connect_tap_restarts_vehicle_wifi_start_dial_while_app_opened_and_audio_profile_leave_it_alone()
{
    let mut wait = searching(
        without_network(),
        around(Link::Working),
        &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
    );
    step(
        &mut wait,
        WaitInput::Stage {
            path: DIAL,
            stage: WirelessStage::WifiDetails,
        },
        &[],
    );
    step(&mut wait, WaitInput::BootstrapHeard(DIAL), &[]);
    step(
        &mut wait,
        WaitInput::Stage {
            path: DIAL,
            stage: WirelessStage::VehicleWifiStart,
        },
        &[],
    );

    step(&mut wait, WaitInput::AppOpened, &[]);
    step(
        &mut wait,
        audio_connected(AudioProfile::HandsFree),
        &[WaitAction::Remember(TripEvent::LinkUp)],
    );
    assert_eq!(
        wait.shown(),
        Some(WaitShown::Connecting(WirelessStage::VehicleWifiStart))
    );

    step(&mut wait, connect_tap(vehicle()), &[stop_path(DIAL)]);
    step(&mut wait, stopped(DIAL), &[WaitAction::Start(DIAL)]);
}

#[test]
fn connect_tap_stops_owned_listen_at_vehicle_wifi_start_and_restarts_listen_and_dial() {
    let mut wait = searching(
        without_network(),
        around(Link::Working),
        &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
    );
    step(
        &mut wait,
        WaitInput::Stage {
            path: LISTEN,
            stage: WirelessStage::WifiDetails,
        },
        &[],
    );
    step(&mut wait, WaitInput::Answered(LISTEN), &[stop_path(DIAL)]);
    step(&mut wait, stopped(DIAL), &[WaitAction::Grant(LISTEN)]);
    step(
        &mut wait,
        WaitInput::Stage {
            path: LISTEN,
            stage: WirelessStage::VehicleWifiStart,
        },
        &[],
    );
    assert_eq!(
        wait.shown(),
        Some(WaitShown::Connecting(WirelessStage::VehicleWifiStart))
    );

    step(&mut wait, connect_tap(vehicle()), &[stop_path(LISTEN)]);
    step(
        &mut wait,
        stopped(LISTEN),
        &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
    );
}

fn connect_via_listen(wait: &mut VehicleWait) {
    step(
        wait,
        WaitInput::Stage {
            path: LISTEN,
            stage: WirelessStage::WifiDetails,
        },
        &[],
    );
    step(
        wait,
        WaitInput::Answered(LISTEN),
        &[WaitAction::Grant(LISTEN)],
    );
    step(
        wait,
        ended(LISTEN, PathResult::Connected(network())),
        &[WaitAction::Connected(LISTEN)],
    );
    assert_eq!(wait.shown(), Some(WaitShown::Projecting));
}

#[test]
fn car_initiated_listen_is_accepted_while_resting_and_bluetooth_lifecycle_controls_listen() {
    let mut wait = VehicleWait::new(remembered(), around(Link::Unknown));
    step(
        &mut wait,
        WaitInput::BluetoothOn,
        &[WaitAction::Start(LISTEN)],
    );
    assert_eq!(wait.shown(), None);

    connect_via_listen(&mut wait);

    step(
        &mut wait,
        WaitInput::ProjectionEnded(ProjectionEnd::Lost),
        &[WaitAction::Start(LISTEN)],
    );
    step(
        &mut wait,
        WaitInput::WifiOn,
        &[WaitAction::Start(REMEMBERED), WaitAction::Start(DIAL)],
    );
    step(
        &mut wait,
        failed(REMEMBERED, FailureReason::VpnCoversVehicle),
        &[
            WaitAction::Remember(TripEvent::NeedsPerson),
            stop_path(DIAL),
            WaitAction::End(WaitEnd::NeedsPerson(FailureReason::VpnCoversVehicle)),
        ],
    );
    step(&mut wait, stopped(DIAL), &[]);
    assert_eq!(wait.shown(), None);

    connect_via_listen(&mut wait);

    step(
        &mut wait,
        WaitInput::ProjectionEnded(ProjectionEnd::Lost),
        &[WaitAction::Start(LISTEN)],
    );
    step(
        &mut wait,
        WaitInput::Refused(WaitRefusal::BackgroundStartNotAllowed),
        &[WaitAction::End(WaitEnd::Refused(
            WaitRefusal::BackgroundStartNotAllowed,
        ))],
    );
    assert_eq!(wait.shown(), None);

    connect_via_listen(&mut wait);

    step(
        &mut wait,
        WaitInput::ProjectionEnded(ProjectionEnd::Lost),
        &[WaitAction::Start(LISTEN)],
    );
    step(
        &mut wait,
        link(Link::Down),
        &[WaitAction::End(WaitEnd::VehicleGone)],
    );
    step(
        &mut wait,
        WaitInput::BluetoothOff,
        &[stop_path(LISTEN), WaitAction::CloseListenServer],
    );
}

#[test]
fn vehicle_not_paired_clears_bluetooth_bootstrap_requirement() {
    let memory = remembered().requiring_bluetooth_bootstrap(true);
    let mut wait = searching(
        memory,
        around(Link::Working),
        &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
    );
    step(
        &mut wait,
        failed(DIAL, FailureReason::VehicleNotPaired),
        &[
            WaitAction::Remember(TripEvent::NeedsPerson),
            stop_path(LISTEN),
            WaitAction::CloseListenServer,
            WaitAction::End(WaitEnd::NeedsPerson(FailureReason::VehicleNotPaired)),
        ],
    );
    assert!(!wait.memory().requires_bluetooth_bootstrap());
    assert_eq!(wait.memory().remembered_wifi_refusals(), 0);
}

#[test]
fn bluetooth_off_then_on_during_projection_or_owned_wifi_rearms_listen_without_bluetooth_off_end() {
    let mut wait = projecting(remembered());
    step(
        &mut wait,
        WaitInput::BluetoothOff,
        &[stop_path(LISTEN), WaitAction::CloseListenServer],
    );
    step(&mut wait, stopped(LISTEN), &[]);
    step(
        &mut wait,
        WaitInput::BluetoothOn,
        &[WaitAction::Start(LISTEN)],
    );
    assert_eq!(wait.shown(), Some(WaitShown::Projecting));

    step(
        &mut wait,
        WaitInput::ProjectionEnded(ProjectionEnd::Lost),
        &[WaitAction::End(WaitEnd::VehicleGone)],
    );
    assert_eq!(wait.shown(), None);

    let mut owned = searching(remembered(), around(Link::Working), &every_path_started());
    step(
        &mut owned,
        WaitInput::Answered(REMEMBERED),
        &[stop_path(DIAL)],
    );
    step(
        &mut owned,
        WaitInput::BluetoothOff,
        &[stop_path(LISTEN), WaitAction::CloseListenServer],
    );
    step(&mut owned, stopped(LISTEN), &[]);
    step(&mut owned, stopped(DIAL), &[WaitAction::Grant(REMEMBERED)]);
    step(
        &mut owned,
        WaitInput::BluetoothOn,
        &[WaitAction::Start(LISTEN)],
    );
    step(
        &mut owned,
        ended(REMEMBERED, PathResult::Connected(network())),
        &[WaitAction::Connected(REMEMBERED)],
    );
    step(
        &mut owned,
        WaitInput::ProjectionEnded(ProjectionEnd::Lost),
        &[WaitAction::End(WaitEnd::VehicleGone)],
    );
}

#[test]
fn remembered_wifi_refusals_persist_across_cold_starts_to_enable_bluetooth_bootstrap() {
    let mut first_drive = searching(remembered(), around(Link::Working), &every_path_started());
    step(
        &mut first_drive,
        ended(REMEMBERED, PathResult::ProjectionRefused),
        &[],
    );
    step(
        &mut first_drive,
        WaitInput::Answered(DIAL),
        &[WaitAction::Grant(DIAL)],
    );
    step(
        &mut first_drive,
        ended(DIAL, PathResult::Connected(network())),
        &[WaitAction::Connected(DIAL)],
    );
    assert!(!first_drive.memory().requires_bluetooth_bootstrap());
    assert_eq!(first_drive.memory().remembered_wifi_refusals(), 1);

    let encoded = first_drive
        .memory()
        .encode()
        .unwrap_or_else(|error| panic!("cannot encode memory: {error}"));
    let reloaded = RememberedVehicle::decode(&encoded)
        .unwrap_or_else(|error| panic!("cannot decode memory: {error}"))
        .vehicle;
    assert_eq!(reloaded.remembered_wifi_refusals(), 1);

    let mut second_drive = searching(reloaded, around(Link::Working), &every_path_started());
    step(
        &mut second_drive,
        ended(REMEMBERED, PathResult::ProjectionRefused),
        &[],
    );
    step(
        &mut second_drive,
        WaitInput::Answered(DIAL),
        &[WaitAction::Grant(DIAL)],
    );
    step(
        &mut second_drive,
        ended(DIAL, PathResult::Connected(network())),
        &[WaitAction::Connected(DIAL)],
    );
    assert!(second_drive.memory().requires_bluetooth_bootstrap());
    assert_eq!(second_drive.memory().remembered_wifi_refusals(), 2);
}

#[test]
fn resting_refusal_and_unpaired_listen_failure_close_the_listen_server() {
    let mut refused = VehicleWait::new(remembered(), around(Link::Unknown));
    step(
        &mut refused,
        WaitInput::BluetoothOn,
        &[WaitAction::Start(LISTEN)],
    );
    step(
        &mut refused,
        WaitInput::Refused(WaitRefusal::NearbyDevicesNotAllowed),
        &[stop_path(LISTEN), WaitAction::CloseListenServer],
    );

    let mut unpaired = VehicleWait::new(remembered(), around(Link::Unknown));
    step(
        &mut unpaired,
        WaitInput::BluetoothOn,
        &[WaitAction::Start(LISTEN)],
    );
    step(
        &mut unpaired,
        failed(LISTEN, FailureReason::VehicleNotPaired),
        &[WaitAction::CloseListenServer],
    );
}

fn wait_with_two_start_refusals() -> VehicleWait {
    let mut wait = VehicleWait::new(remembered(), around(Link::Down));
    step(
        &mut wait,
        link(Link::Up),
        &[
            WaitAction::Remember(TripEvent::LinkUp),
            WaitAction::Start(LISTEN),
            WaitAction::Start(REMEMBERED),
            WaitAction::Held {
                path: DIAL,
                hold: Hold::LinkNotEncrypted,
            },
        ],
    );
    step(
        &mut wait,
        ended(REMEMBERED, PathResult::ProjectionRefused),
        &[],
    );
    step(&mut wait, link(Link::Working), &[WaitAction::Start(DIAL)]);
    step(
        &mut wait,
        WaitInput::Stage {
            path: DIAL,
            stage: WirelessStage::WifiDetails,
        },
        &[],
    );
    step(&mut wait, WaitInput::BootstrapHeard(DIAL), &[]);
    step(
        &mut wait,
        WaitInput::Stage {
            path: DIAL,
            stage: WirelessStage::VehicleWifiStart,
        },
        &[],
    );
    step(&mut wait, WaitInput::WifiStartRefused(DIAL), &[]);
    step(&mut wait, WaitInput::WifiStartRefused(DIAL), &[]);
    wait
}

#[test]
fn summary_reports_holds_silent_dial_last_attempt_and_start_refusals() {
    use std::time::Duration;

    use librehup_wireless_wait::{AttemptOutcome, IdleReason, RadioState};

    let mut wait = VehicleWait::new(remembered(), around(Link::Down));
    step(
        &mut wait,
        link(Link::Up),
        &[
            WaitAction::Remember(TripEvent::LinkUp),
            WaitAction::Start(LISTEN),
            WaitAction::Start(REMEMBERED),
            WaitAction::Held {
                path: DIAL,
                hold: Hold::LinkNotEncrypted,
            },
        ],
    );
    assert_eq!(
        wait.summary()
            .idle_reason(RadioState::On, RadioState::On, None, None, None),
        IdleReason::Connecting(WirelessStage::Bluetooth)
    );
    step(
        &mut wait,
        ended(REMEMBERED, PathResult::ProjectionRefused),
        &[],
    );
    let held_summary = wait.summary();
    assert_eq!(
        held_summary.idle_reason(RadioState::On, RadioState::On, None, None, None),
        IdleReason::Held(Hold::LinkNotEncrypted)
    );
    assert_eq!(
        held_summary.last_attempt.map(|a| (a.path, a.outcome)),
        Some((REMEMBERED, AttemptOutcome::ProjectionRefused))
    );

    step(&mut wait, link(Link::Working), &[WaitAction::Start(DIAL)]);
    step(
        &mut wait,
        WaitInput::Stage {
            path: DIAL,
            stage: WirelessStage::WifiDetails,
        },
        &[],
    );
    assert_eq!(
        wait.summary()
            .idle_reason(RadioState::On, RadioState::On, None, None, None),
        IdleReason::WaitingForVehicle {
            active_dial: true,
            listening: true,
        }
    );

    let refused = wait_with_two_start_refusals();
    assert_eq!(
        refused.summary().idle_reason(
            RadioState::On,
            RadioState::On,
            None,
            None,
            Some(Duration::from_secs(15)),
        ),
        IdleReason::VehicleRefusingStart {
            count: 2,
            since: Some(Duration::from_secs(15)),
        }
    );
}

#[test]
fn single_transient_start_refusal_stays_connecting_and_clears_on_wifi_join() {
    use std::time::Duration;

    use librehup_wireless_wait::{IdleReason, RadioState};

    let mut wait = searching(
        without_network(),
        around(Link::Working),
        &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
    );
    step(
        &mut wait,
        WaitInput::Stage {
            path: DIAL,
            stage: WirelessStage::VehicleWifiStart,
        },
        &[],
    );
    step(&mut wait, WaitInput::WifiStartRefused(DIAL), &[]);
    assert_eq!(wait.summary().start_refusals, 1);
    assert_eq!(
        wait.summary().idle_reason(
            RadioState::On,
            RadioState::On,
            None,
            None,
            Some(Duration::from_secs(2)),
        ),
        IdleReason::Connecting(WirelessStage::VehicleWifiStart)
    );

    step(
        &mut wait,
        WaitInput::Stage {
            path: DIAL,
            stage: WirelessStage::WifiJoin,
        },
        &[],
    );
    assert_eq!(wait.summary().start_refusals, 0);
}

#[test]
fn start_refusals_accumulate_across_retries_and_report_when_idle_or_repeated() {
    use std::time::Duration;

    use librehup_wireless_wait::{IdleReason, RadioState};

    let mut wait = searching(
        without_network(),
        around(Link::Working),
        &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
    );
    step(
        &mut wait,
        WaitInput::Stage {
            path: DIAL,
            stage: WirelessStage::VehicleWifiStart,
        },
        &[],
    );
    step(&mut wait, WaitInput::WifiStartRefused(DIAL), &[]);
    step(
        &mut wait,
        failed(DIAL, FailureReason::VehicleWifiNotStarted),
        &[],
    );
    assert_eq!(wait.summary().start_refusals, 1);
    assert_eq!(
        wait.summary().idle_reason(
            RadioState::On,
            RadioState::On,
            None,
            None,
            Some(Duration::from_secs(5)),
        ),
        IdleReason::VehicleRefusingStart {
            count: 1,
            since: Some(Duration::from_secs(5)),
        }
    );

    step(&mut wait, WaitInput::WifiOn, &[WaitAction::Start(DIAL)]);
    assert_eq!(wait.summary().start_refusals, 1);
    step(
        &mut wait,
        WaitInput::Stage {
            path: DIAL,
            stage: WirelessStage::VehicleWifiStart,
        },
        &[],
    );
    assert_eq!(
        wait.summary().idle_reason(
            RadioState::On,
            RadioState::On,
            None,
            None,
            Some(Duration::from_secs(7)),
        ),
        IdleReason::Connecting(WirelessStage::VehicleWifiStart)
    );
    step(&mut wait, WaitInput::WifiStartRefused(DIAL), &[]);
    assert_eq!(wait.summary().start_refusals, 2);
    assert_eq!(
        wait.summary().idle_reason(
            RadioState::On,
            RadioState::On,
            None,
            None,
            Some(Duration::from_secs(8)),
        ),
        IdleReason::VehicleRefusingStart {
            count: 2,
            since: Some(Duration::from_secs(8)),
        }
    );
}

#[test]
fn start_refusals_survive_resting_after_vehicle_wifi_not_started() {
    use std::time::Duration;

    use librehup_wireless_wait::{IdleReason, RadioState};

    let mut wait = searching(
        without_network(),
        around(Link::Working),
        &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
    );
    step(
        &mut wait,
        failed(LISTEN, FailureReason::ConnectionFailed),
        &[],
    );
    step(
        &mut wait,
        WaitInput::Stage {
            path: DIAL,
            stage: WirelessStage::VehicleWifiStart,
        },
        &[],
    );
    step(&mut wait, WaitInput::WifiStartRefused(DIAL), &[]);
    step(
        &mut wait,
        failed(DIAL, FailureReason::VehicleWifiNotStarted),
        &[WaitAction::End(WaitEnd::Failed(
            FailureReason::VehicleWifiNotStarted,
        ))],
    );
    assert_eq!(wait.summary().start_refusals, 1);

    step(
        &mut wait,
        WaitInput::WifiOn,
        &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
    );
    assert_eq!(wait.summary().start_refusals, 1);
    step(
        &mut wait,
        WaitInput::Stage {
            path: DIAL,
            stage: WirelessStage::VehicleWifiStart,
        },
        &[],
    );
    step(&mut wait, WaitInput::WifiStartRefused(DIAL), &[]);
    assert_eq!(wait.summary().start_refusals, 2);
    assert_eq!(
        wait.summary().idle_reason(
            RadioState::On,
            RadioState::On,
            None,
            None,
            Some(Duration::from_secs(10)),
        ),
        IdleReason::VehicleRefusingStart {
            count: 2,
            since: Some(Duration::from_secs(10)),
        }
    );
}

#[test]
fn wifi_start_answered_clears_prior_start_refusal_before_next_attempt() {
    use std::time::Duration;

    use librehup_wireless_wait::{IdleReason, RadioState};

    let mut wait = searching(
        without_network(),
        around(Link::Working),
        &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
    );
    step(
        &mut wait,
        WaitInput::Stage {
            path: DIAL,
            stage: WirelessStage::VehicleWifiStart,
        },
        &[],
    );
    step(&mut wait, WaitInput::WifiStartRefused(DIAL), &[]);
    assert_eq!(wait.summary().start_refusals, 1);

    step(&mut wait, WaitInput::WifiStartAnswered(DIAL), &[]);
    assert_eq!(wait.summary().start_refusals, 0);

    step(
        &mut wait,
        failed(DIAL, FailureReason::ConnectionFailed),
        &[],
    );
    step(&mut wait, WaitInput::WifiOn, &[WaitAction::Start(DIAL)]);
    step(
        &mut wait,
        WaitInput::Stage {
            path: DIAL,
            stage: WirelessStage::VehicleWifiStart,
        },
        &[],
    );
    step(&mut wait, WaitInput::WifiStartRefused(DIAL), &[]);
    assert_eq!(wait.summary().start_refusals, 1);
    assert!(!wait.summary().shows_start_refusals());
    assert_eq!(
        wait.summary().idle_reason(
            RadioState::On,
            RadioState::On,
            None,
            None,
            Some(Duration::from_secs(3)),
        ),
        IdleReason::Connecting(WirelessStage::VehicleWifiStart)
    );
}

#[test]
fn non_refusal_dial_failure_clears_start_refusals_so_idle_does_not_report_refusal() {
    use std::time::Duration;

    use librehup_wireless_wait::{IdleReason, RadioState};

    for (answered_first, reason) in [
        (true, FailureReason::VehicleWifiDisabled),
        (false, FailureReason::ConnectionFailed),
    ] {
        let mut wait = searching(
            without_network(),
            around(Link::Working),
            &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
        );
        step(
            &mut wait,
            WaitInput::Stage {
                path: DIAL,
                stage: WirelessStage::VehicleWifiStart,
            },
            &[],
        );
        step(&mut wait, WaitInput::WifiStartRefused(DIAL), &[]);
        assert_eq!(wait.summary().start_refusals, 1);

        if answered_first {
            step(&mut wait, WaitInput::WifiStartAnswered(DIAL), &[]);
        }
        step(&mut wait, failed(DIAL, reason), &[]);
        assert_eq!(wait.summary().start_refusals, 0);
        assert!(!wait.summary().shows_start_refusals());
        assert_eq!(
            wait.summary().idle_reason(
                RadioState::On,
                RadioState::On,
                None,
                None,
                Some(Duration::from_secs(4)),
            ),
            IdleReason::WaitingForVehicle {
                active_dial: false,
                listening: true,
            }
        );
    }
}

#[test]
fn resting_listen_non_refusal_failure_clears_start_refusals() {
    for (answered_first, reason) in [
        (true, FailureReason::VehicleWifiDisabled),
        (false, FailureReason::ConnectionFailed),
    ] {
        let mut wait = VehicleWait::new(without_network(), around(Link::Down));
        step(
            &mut wait,
            WaitInput::BluetoothOn,
            &[WaitAction::Start(LISTEN)],
        );
        step(
            &mut wait,
            WaitInput::Stage {
                path: LISTEN,
                stage: WirelessStage::VehicleWifiStart,
            },
            &[],
        );
        step(&mut wait, WaitInput::WifiStartRefused(LISTEN), &[]);
        assert_eq!(wait.summary().start_refusals, 1);

        if answered_first {
            step(&mut wait, WaitInput::WifiStartAnswered(LISTEN), &[]);
        }
        step(
            &mut wait,
            failed(LISTEN, reason),
            &[WaitAction::Start(LISTEN)],
        );
        assert_eq!(wait.summary().start_refusals, 0);
    }
}

#[test]
fn unrelated_listen_failure_at_bluetooth_does_not_clear_dial_start_refusals() {
    use std::time::Duration;

    use librehup_wireless_wait::{IdleReason, RadioState};

    let mut wait = wait_with_two_start_refusals();
    step(
        &mut wait,
        WaitInput::Stage {
            path: LISTEN,
            stage: WirelessStage::Bluetooth,
        },
        &[],
    );
    step(
        &mut wait,
        failed(LISTEN, FailureReason::ConnectionFailed),
        &[],
    );
    assert_eq!(wait.summary().start_refusals, 2);
    assert_eq!(
        wait.summary().idle_reason(
            RadioState::On,
            RadioState::On,
            None,
            None,
            Some(Duration::from_secs(15)),
        ),
        IdleReason::VehicleRefusingStart {
            count: 2,
            since: Some(Duration::from_secs(15)),
        }
    );
}

#[test]
fn summary_priority_stop_and_radios_override_start_refusals() {
    use std::time::Duration;

    use librehup_wireless_wait::{IdleReason, RadioState, WaitActivity};

    let mut wait = wait_with_two_start_refusals();

    let mut with_refusals = wait.summary();
    with_refusals.activity = WaitActivity::StoppedByUser;
    assert_eq!(
        with_refusals.idle_reason(
            RadioState::On,
            RadioState::On,
            None,
            Some(Duration::from_secs(5)),
            Some(Duration::from_secs(15)),
        ),
        IdleReason::StoppedByUser {
            since: Some(Duration::from_secs(5)),
        }
    );
    with_refusals.activity = WaitActivity::NeedsUserAction(FailureReason::VpnCoversVehicle);
    assert_eq!(
        with_refusals.idle_reason(
            RadioState::On,
            RadioState::On,
            None,
            None,
            Some(Duration::from_secs(15)),
        ),
        IdleReason::NeedsUserAction(FailureReason::VpnCoversVehicle)
    );
    with_refusals.activity = WaitActivity::Connecting(WirelessStage::WifiJoin);
    assert_eq!(
        with_refusals.idle_reason(
            RadioState::On,
            RadioState::On,
            None,
            None,
            Some(Duration::from_secs(15)),
        ),
        IdleReason::Connecting(WirelessStage::WifiJoin)
    );

    step(
        &mut wait,
        WaitInput::Stop,
        &[
            WaitAction::Remember(TripEvent::StoppedByUser),
            stop_path(DIAL),
            WaitAction::End(WaitEnd::StoppedByUser),
        ],
    );
    step(&mut wait, stopped(DIAL), &[]);
    assert_eq!(wait.summary().start_refusals, 0);
    assert_eq!(
        wait.summary().idle_reason(
            RadioState::On,
            RadioState::On,
            None,
            Some(Duration::from_secs(5)),
            None,
        ),
        IdleReason::StoppedByUser {
            since: Some(Duration::from_secs(5)),
        }
    );
    assert_eq!(
        wait.summary().idle_reason(
            RadioState::Off,
            RadioState::On,
            None,
            Some(Duration::from_secs(5)),
            None,
        ),
        IdleReason::BluetoothOff
    );
    assert_eq!(
        wait.summary().idle_reason(
            RadioState::On,
            RadioState::Off,
            None,
            Some(Duration::from_secs(5)),
            None,
        ),
        IdleReason::WifiOff
    );
}

#[test]
fn stop_while_link_down_does_not_block_next_link_up() {
    let mut wait = VehicleWait::new(without_network(), around(Link::Down));
    step(
        &mut wait,
        connect_tap(vehicle()),
        &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
    );

    step(
        &mut wait,
        WaitInput::Stop,
        &[stop_path(DIAL), WaitAction::End(WaitEnd::StoppedByUser)],
    );
    assert!(!wait.memory().trip().stopped_by_user());
    step(&mut wait, stopped(DIAL), &[]);

    step(
        &mut wait,
        link(Link::Up),
        &[
            WaitAction::Remember(TripEvent::LinkUp),
            WaitAction::Held {
                path: DIAL,
                hold: Hold::LinkNotEncrypted,
            },
        ],
    );
    step(&mut wait, link(Link::Working), &[WaitAction::Start(DIAL)]);
}

#[test]
fn stop_while_link_unknown_stays_stopped_until_manual_connect_or_link_down() {
    let mut manual_wait = VehicleWait::new(without_network(), around(Link::Unknown));
    step(
        &mut manual_wait,
        connect_tap(vehicle()),
        &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
    );
    step(
        &mut manual_wait,
        WaitInput::Stop,
        &[
            WaitAction::Remember(TripEvent::StoppedByUser),
            stop_path(DIAL),
            WaitAction::End(WaitEnd::StoppedByUser),
        ],
    );
    assert!(manual_wait.memory().trip().stopped_by_user());
    step(&mut manual_wait, stopped(DIAL), &[]);

    step(
        &mut manual_wait,
        audio_connected(AudioProfile::HandsFree),
        &[
            WaitAction::Remember(TripEvent::LinkUp),
            WaitAction::Held {
                path: DIAL,
                hold: Hold::DialsPaused,
            },
        ],
    );
    assert!(manual_wait.memory().trip().stopped_by_user());
    step(&mut manual_wait, link(Link::Working), &[]);
    assert!(manual_wait.memory().trip().stopped_by_user());
    step(&mut manual_wait, WaitInput::AppOpened, &[]);
    assert!(manual_wait.memory().trip().stopped_by_user());

    step(
        &mut manual_wait,
        connect_tap(vehicle()),
        &[
            WaitAction::Remember(TripEvent::PersonActed(PersonAct::ConnectTap)),
            WaitAction::Start(DIAL),
        ],
    );
    assert!(!manual_wait.memory().trip().stopped_by_user());

    let mut link_down_wait = VehicleWait::new(without_network(), around(Link::Unknown));
    step(
        &mut link_down_wait,
        connect_tap(vehicle()),
        &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
    );
    step(
        &mut link_down_wait,
        WaitInput::Stop,
        &[
            WaitAction::Remember(TripEvent::StoppedByUser),
            stop_path(DIAL),
            WaitAction::End(WaitEnd::StoppedByUser),
        ],
    );
    step(&mut link_down_wait, stopped(DIAL), &[]);
    step(
        &mut link_down_wait,
        link(Link::Working),
        &[
            WaitAction::Remember(TripEvent::LinkUp),
            WaitAction::Held {
                path: DIAL,
                hold: Hold::DialsPaused,
            },
        ],
    );
    step(
        &mut link_down_wait,
        link(Link::Down),
        &[
            WaitAction::Remember(TripEvent::LinkDown),
            WaitAction::End(WaitEnd::VehicleGone),
        ],
    );
    assert!(!link_down_wait.memory().trip().stopped_by_user());
    step(
        &mut link_down_wait,
        link(Link::Up),
        &[
            WaitAction::Remember(TripEvent::LinkUp),
            WaitAction::Held {
                path: DIAL,
                hold: Hold::LinkNotEncrypted,
            },
        ],
    );
    step(
        &mut link_down_wait,
        link(Link::Working),
        &[WaitAction::Start(DIAL)],
    );
}

#[test]
fn stop_while_working_stays_stopped_across_same_link_events_and_clears_on_link_down() {
    let mut wait = searching(
        without_network(),
        around(Link::Working),
        &[WaitAction::Start(LISTEN), WaitAction::Start(DIAL)],
    );

    step(
        &mut wait,
        WaitInput::Stop,
        &[
            WaitAction::Remember(TripEvent::StoppedByUser),
            stop_path(DIAL),
            WaitAction::End(WaitEnd::StoppedByUser),
        ],
    );
    step(&mut wait, stopped(DIAL), &[]);
    assert!(wait.memory().trip().stopped_by_user());

    step(
        &mut wait,
        link(Link::Working),
        &[
            WaitAction::Remember(TripEvent::LinkUp),
            WaitAction::Held {
                path: DIAL,
                hold: Hold::DialsPaused,
            },
        ],
    );
    step(&mut wait, audio_connected(AudioProfile::HandsFree), &[]);
    step(
        &mut wait,
        audio_present(vehicle().address, AudioProfile::HandsFree),
        &[],
    );
    assert!(wait.memory().trip().stopped_by_user());

    step(
        &mut wait,
        link(Link::Down),
        &[
            WaitAction::Remember(TripEvent::LinkDown),
            WaitAction::End(WaitEnd::VehicleGone),
        ],
    );
    assert!(!wait.memory().trip().stopped_by_user());

    step(
        &mut wait,
        link(Link::Up),
        &[
            WaitAction::Remember(TripEvent::LinkUp),
            WaitAction::Held {
                path: DIAL,
                hold: Hold::LinkNotEncrypted,
            },
        ],
    );
    step(&mut wait, link(Link::Working), &[WaitAction::Start(DIAL)]);
}

#[test]
fn cold_restart_with_legacy_stopped_record_does_not_block_auto_connect_on_startup() {
    let base_toml = match remembered().encode() {
        Ok(text) => text,
        Err(error) => panic!("failed to encode test vehicle: {error}"),
    };
    let legacy_toml = base_toml.replace("[trip]\n", "[trip]\nstopped_by_user = true\n");
    let decoded = match RememberedVehicle::decode(&legacy_toml) {
        Ok(decoded) => decoded,
        Err(error) => panic!("failed to decode legacy stopped vehicle: {error}"),
    };
    assert!(!decoded.vehicle.trip().stopped_by_user());

    let mut wait = VehicleWait::new(decoded.vehicle, around(Link::Unknown));
    step(
        &mut wait,
        audio_present(vehicle().address, AudioProfile::HandsFree),
        &[WaitAction::Start(LISTEN)],
    );
    step(
        &mut wait,
        audio_connected(AudioProfile::HandsFree),
        &[
            WaitAction::Remember(TripEvent::LinkUp),
            WaitAction::Start(REMEMBERED),
            WaitAction::Start(DIAL),
        ],
    );
}

#[test]
fn fresh_link_up_from_link_down_clears_stopped_by_user() {
    let stale_stop = after(&without_network(), &[TripEvent::StoppedByUser]);
    let mut wait = VehicleWait::new(stale_stop, around(Link::Down));

    step(
        &mut wait,
        link(Link::Up),
        &[
            WaitAction::Remember(TripEvent::LinkUp),
            WaitAction::Start(LISTEN),
            WaitAction::Held {
                path: DIAL,
                hold: Hold::LinkNotEncrypted,
            },
        ],
    );
    assert!(!wait.memory().trip().stopped_by_user());
}
