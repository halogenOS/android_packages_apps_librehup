// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_media_core::MediaAction;
use librehup_media_core::NowPlaying;
use librehup_media_core::PlaybackState::{Paused, Playing};
use librehup_media_sessions::Candidate;

use crate::world::{Binding, PODCASTS, VLC, Vehicle, session_key, to_track, track_key};

#[test]
fn the_sdk_track_of_a_package_comes_before_its_sessions() {
    let mut vehicle = Vehicle::new();
    vehicle.device.plays(VLC, "handed", "Handed", Playing);
    vehicle.device.hand(VLC, "handed");
    vehicle.device.plays(VLC, "VLC", "Listed", Playing);
    vehicle.device.send_track(Binding(1), VLC, "Track", Paused);

    assert_eq!(
        vehicle.shown(),
        Some((track_key(VLC), Some("Track".to_owned())))
    );
    assert_eq!(
        vehicle.press(MediaAction::Play),
        [to_track(Binding(1), MediaAction::Play)]
    );
}

#[test]
fn a_handed_session_of_a_package_comes_before_the_sessions_the_device_lists() {
    let mut vehicle = Vehicle::new();
    vehicle.device.plays(VLC, "VLC", "Listed", Playing);
    vehicle.device.plays(VLC, "handed", "Handed", Paused);
    vehicle.device.hand(VLC, "handed");

    assert_eq!(vehicle.shown_key(), Some(session_key(VLC, "handed")));
}

#[test]
fn a_session_handed_in_an_earlier_following_is_not_handed_in_the_current_one() {
    let mut vehicle = Vehicle::new();
    let earlier = vehicle.device.follow(VLC, "handed");
    vehicle.reconnect();
    vehicle.device.plays(VLC, "first", "First", Paused);
    vehicle.device.plays(VLC, "second", "Second", Playing);
    let _handed_by_the_earlier_following = vehicle.device.handed.insert(earlier);

    assert_eq!(
        vehicle.device.session(VLC, "first").number(),
        earlier.number()
    );
    assert_eq!(vehicle.shown_key(), Some(session_key(VLC, "second")));
}

#[test]
fn among_listed_sessions_of_a_package_the_playing_one_stands_for_it() {
    let mut vehicle = Vehicle::new();
    vehicle.device.plays(VLC, "first", "First", Paused);
    vehicle.device.plays(VLC, "second", "Second", Playing);

    assert_eq!(vehicle.shown_key(), Some(session_key(VLC, "second")));
}

#[test]
fn each_package_has_one_entry() {
    let mut vehicle = Vehicle::new();
    vehicle.device.plays(VLC, "VLC", "Listed", Playing);
    vehicle.device.plays(VLC, "other", "Other", Playing);
    vehicle.device.send_track(Binding(1), VLC, "Track", Playing);
    vehicle
        .device
        .plays(PODCASTS, "AntennaPod", "Episode 214", Paused);
    vehicle.follow();

    let candidates = vehicle.device.candidates();
    let entries = vehicle.media.entries(&candidates);

    let keys: Vec<_> = entries.iter().map(|entry| entry.key().clone()).collect();
    assert_eq!(keys, [track_key(VLC), session_key(PODCASTS, "AntennaPod")]);
}

#[test]
fn an_sdk_track_without_media_is_no_candidate() {
    let candidate = Candidate::sdk_track(Binding(1), NowPlaying::NoMedia);

    assert!(candidate.is_none());
}
