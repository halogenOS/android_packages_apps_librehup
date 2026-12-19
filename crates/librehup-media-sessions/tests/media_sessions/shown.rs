// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_media_core::PlaybackState::{Paused, Playing};

use crate::world::{PODCASTS, VLC, Vehicle, session_key};

#[test]
fn a_playing_session_is_shown_before_a_paused_one() {
    let mut vehicle = Vehicle::new();
    vehicle
        .device
        .plays(VLC, "VLC", "Cape Horn Lights", Playing);
    vehicle.follow();
    vehicle
        .device
        .plays(PODCASTS, "AntennaPod", "Episode 214", Paused);

    assert_eq!(
        vehicle.shown(),
        Some((session_key(VLC, "VLC"), Some("Cape Horn Lights".to_owned())))
    );
}

#[test]
fn among_paused_sessions_the_one_active_last_is_shown() {
    let mut vehicle = Vehicle::new();
    vehicle
        .device
        .plays(VLC, "VLC", "Cape Horn Lights", Playing);
    vehicle.follow();
    vehicle
        .device
        .plays(PODCASTS, "AntennaPod", "Episode 214", Playing);
    vehicle.follow();
    vehicle.device.set_state(VLC, "VLC", Paused);
    vehicle.device.set_state(PODCASTS, "AntennaPod", Paused);

    assert_eq!(
        vehicle.shown_key(),
        Some(session_key(PODCASTS, "AntennaPod"))
    );

    vehicle.device.set_state(VLC, "VLC", Playing);
    vehicle.follow();
    vehicle.device.set_state(VLC, "VLC", Paused);

    assert_eq!(vehicle.shown_key(), Some(session_key(VLC, "VLC")));
}

#[test]
fn among_paused_sessions_the_one_that_played_until_later_is_shown() {
    let mut vehicle = Vehicle::new();
    vehicle
        .device
        .plays(VLC, "VLC", "Cape Horn Lights", Playing);
    vehicle.follow();
    vehicle
        .device
        .plays(PODCASTS, "AntennaPod", "Episode 214", Playing);
    vehicle.follow();
    vehicle.device.set_state(PODCASTS, "AntennaPod", Paused);
    vehicle.follow();
    vehicle.device.set_state(VLC, "VLC", Paused);

    assert_eq!(vehicle.shown_key(), Some(session_key(VLC, "VLC")));
}

#[test]
fn among_playing_sessions_the_one_that_started_last_is_shown() {
    let mut vehicle = Vehicle::new();
    vehicle
        .device
        .plays(PODCASTS, "AntennaPod", "Episode 214", Playing);
    vehicle.follow();
    vehicle
        .device
        .plays(VLC, "VLC", "Cape Horn Lights", Playing);

    assert_eq!(vehicle.shown_key(), Some(session_key(VLC, "VLC")));
}

#[test]
fn a_session_that_keeps_playing_stays_behind_one_that_started_after_it() {
    let mut vehicle = Vehicle::new();
    vehicle
        .device
        .plays(VLC, "VLC", "Cape Horn Lights", Playing);
    vehicle.follow();
    vehicle
        .device
        .plays(PODCASTS, "AntennaPod", "Episode 214", Playing);
    vehicle.follow();
    vehicle.device.plays(VLC, "VLC", "Southern Drift", Playing);

    assert_eq!(
        vehicle.shown_key(),
        Some(session_key(PODCASTS, "AntennaPod"))
    );
}

#[test]
fn nothing_is_shown_without_a_session_with_media() {
    let mut vehicle = Vehicle::new();
    let _followed_without_media = vehicle.device.follow(VLC, "VLC");

    assert_eq!(vehicle.shown(), None);
}
