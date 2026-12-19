// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeSet;

use librehup_media_core::{FollowerId, MediaAction, MediaSessionId, PlaybackState, Player};

use super::{
    FakeBinder, VEHICLE, Vehicle, attached, connected, contract, hosted, music, radio, track,
    track_in,
};
use crate::{BindingId, Change, HostedApps, HostedTrack, ServiceName, TrackOffer};

pub(super) const MUSIC: i64 = 1;
pub(super) const RADIO: i64 = 2;

pub(super) fn both_attached() -> Vehicle {
    let mut vehicle = Vehicle::attached();
    vehicle.apply(Change::Listed(vec![hosted(music()), hosted(radio())]));
    vehicle.apply(connected(RADIO));
    vehicle.apply(attached(RADIO, TrackOffer::Offered));
    let _calls_checked_by_the_hosting_tests = vehicle.binder.take();
    vehicle
}

pub(super) fn paused(title: &str) -> HostedTrack {
    track_in(Some(PlaybackState::Paused), title)
}

fn tracks(vehicle: &Vehicle) -> Vec<(ServiceName, i64, Option<String>)> {
    (vehicle.apps.tracks())
        .map(|listed| {
            let title = match &listed.track.player {
                Player::Loaded { media, .. } => media.title.clone(),
                Player::NoMedia => None,
            };
            (listed.app.clone(), listed.binding.as_i64(), title)
        })
        .collect()
}

fn handed(vehicle: &Vehicle) -> Vec<(ServiceName, MediaSessionId)> {
    (vehicle.apps.handed_sessions())
        .map(|(app, session)| (app.clone(), session))
        .collect()
}

const FOLLOWER: FollowerId = FollowerId::new(1);

fn session(number: i64) -> MediaSessionId {
    MediaSessionId::new(FOLLOWER, number)
}

fn hand(binding: i64, number: i64) -> Change<super::Refused> {
    Change::SessionHanded {
        binding: BindingId::new(binding),
        session: session(number),
    }
}

fn withdraw(binding: i64, follower: FollowerId) -> Change<super::Refused> {
    Change::SessionWithdrawn {
        binding: BindingId::new(binding),
        follower,
    }
}

#[test]
fn no_track_is_listed_without_a_vehicle_or_before_a_track_arrives() {
    let apps = HostedApps::<FakeBinder>::new(contract());
    assert_eq!(apps.tracks().count(), 0);

    let vehicle = both_attached();
    assert_eq!(tracks(&vehicle), []);
}

#[test]
fn the_newest_track_of_each_attached_app_is_listed_with_its_binding_and_keys() {
    let mut vehicle = both_attached();
    let keys = BTreeSet::from([MediaAction::Pause, MediaAction::SkipToNext]);
    vehicle.send(
        MUSIC,
        HostedTrack {
            actions: keys.clone(),
            ..track("Song")
        },
    );
    vehicle.send(RADIO, paused("Station"));
    vehicle.send(RADIO, paused("Next Station"));

    assert_eq!(
        tracks(&vehicle),
        [
            (music(), MUSIC, Some("Song".to_owned())),
            (radio(), RADIO, Some("Next Station".to_owned())),
        ]
    );
    let music_keys = (vehicle.apps.tracks())
        .find(|listed| listed.binding.as_i64() == MUSIC)
        .map(|listed| listed.track.actions.clone());
    assert_eq!(music_keys, Some(keys));
}

#[test]
fn an_app_that_is_no_longer_attached_lists_no_track() {
    let changes = [
        Change::Disconnected(BindingId::new(MUSIC)),
        Change::Died(BindingId::new(MUSIC)),
        Change::NoBinder(BindingId::new(MUSIC)),
        Change::Listed(vec![hosted(radio())]),
    ];
    for change in changes {
        let mut vehicle = both_attached();
        vehicle.send_track(MUSIC, "Song");
        vehicle.send(RADIO, paused("Station"));

        vehicle.apply(change);

        assert_eq!(
            tracks(&vehicle),
            [(radio(), RADIO, Some("Station".to_owned()))]
        );
    }

    let mut vehicle = both_attached();
    vehicle.send_track(MUSIC, "Song");
    assert!(vehicle.apps.vehicle_disconnected(VEHICLE).is_empty());
    assert_eq!(tracks(&vehicle), []);
}

#[test]
fn a_session_handed_by_an_attached_app_is_listed_until_it_is_withdrawn() {
    let mut vehicle = both_attached();

    vehicle.apply(hand(MUSIC, 7));
    vehicle.apply(hand(RADIO, 8));
    vehicle.apply(hand(RADIO, 9));
    assert_eq!(
        handed(&vehicle),
        [(music(), session(7)), (radio(), session(9))]
    );

    vehicle.apply(withdraw(MUSIC, FOLLOWER));
    assert_eq!(handed(&vehicle), [(radio(), session(9))]);
}

#[test]
fn a_session_handed_while_the_app_attaches_is_listed_once_it_is_attached() {
    let mut vehicle = Vehicle::with_binding();
    vehicle.apply(connected(MUSIC));

    vehicle.apply(hand(MUSIC, 7));
    assert_eq!(handed(&vehicle), []);

    vehicle.apply(attached(MUSIC, TrackOffer::Offered));
    assert_eq!(handed(&vehicle), [(music(), session(7))]);
}

#[test]
fn a_session_handed_and_withdrawn_while_the_app_attaches_is_not_listed() {
    let mut vehicle = Vehicle::with_binding();
    vehicle.apply(connected(MUSIC));
    vehicle.apply(hand(MUSIC, 7));
    vehicle.apply(withdraw(MUSIC, FOLLOWER));

    vehicle.apply(attached(MUSIC, TrackOffer::Offered));

    assert_eq!(handed(&vehicle), []);
}

#[test]
fn a_withdrawal_by_another_follower_keeps_the_handed_session() {
    let mut vehicle = both_attached();
    vehicle.apply(hand(MUSIC, 7));

    vehicle.apply(withdraw(MUSIC, FOLLOWER.next()));

    assert_eq!(handed(&vehicle), [(music(), session(7))]);
}

#[test]
fn a_session_handed_before_the_attach_or_by_an_app_that_left_is_not_listed() {
    let mut vehicle = Vehicle::with_binding();
    vehicle.apply(hand(MUSIC, 7));
    vehicle.apply(connected(MUSIC));
    vehicle.apply(attached(MUSIC, TrackOffer::Offered));
    assert_eq!(handed(&vehicle), []);

    vehicle.apply(hand(MUSIC, 7));
    vehicle.apply(Change::Disconnected(BindingId::new(MUSIC)));
    assert_eq!(handed(&vehicle), []);
}
