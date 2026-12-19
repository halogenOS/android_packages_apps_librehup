// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeSet;

use librehup_media_core::MediaAction::{
    FastForward, Pause, Play, PlayPause, Rewind, SkipToNext, SkipToPrevious,
};
use librehup_media_core::PlaybackState::{Paused, Playing};
use librehup_media_core::{MediaAction, PlaybackState, TransportAction};
use librehup_media_sessions::{Control, DeviceSessionChange, SessionPlayback};

use crate::world::{
    Binding, Disk, PODCASTS, RADIO, VLC, Vehicle, session_key, to_session, to_track, track_key,
};

fn two_playing_one_paused() -> Vehicle {
    let mut vehicle = Vehicle::new();
    vehicle
        .device
        .plays(PODCASTS, "AntennaPod", "Episode 214", Paused);
    vehicle
        .device
        .plays(VLC, "VLC", "Cape Horn Lights", Playing);
    vehicle
        .device
        .send_track(Binding(1), RADIO, "Radio Patagonia", Playing);
    vehicle
}

fn paused_by_the_vehicle(vehicle: &mut Vehicle) {
    let _pauses_checked_elsewhere = vehicle.press(Pause);
    vehicle.device.set_state(VLC, "VLC", Paused);
    vehicle
        .device
        .send_track(Binding(1), RADIO, "Radio Patagonia", Paused);
}

#[track_caller]
fn assert_same_controls(sent: &[Control<Binding>], expected: &[Control<Binding>]) {
    assert_eq!(sent.len(), expected.len(), "{sent:?}");
    for control in expected {
        assert!(sent.contains(control), "{control:?} missing in {sent:?}");
    }
}

fn offering(state: PlaybackState, actions: &[MediaAction]) -> SessionPlayback {
    SessionPlayback {
        state: Some(state),
        position: None,
        actions: actions.iter().copied().collect(),
    }
}

#[test]
fn vehicle_pause_pauses_every_playing_session_and_saves_them() {
    let mut vehicle = two_playing_one_paused();

    let controls = vehicle.press(Pause);

    let vlc = to_session(&vehicle.device, VLC, "VLC", Pause);
    assert_same_controls(&controls, &[to_track(Binding(1), Pause), vlc]);
    let paused = BTreeSet::from([session_key(VLC, "VLC"), track_key(RADIO)]);
    assert_eq!(vehicle.media.paused(), &paused);
    assert_eq!(vehicle.disk.saved(), paused);
}

#[test]
fn vehicle_play_resumes_exactly_the_sessions_the_vehicle_paused() {
    let mut vehicle = two_playing_one_paused();
    paused_by_the_vehicle(&mut vehicle);

    let controls = vehicle.press(Play);

    let vlc = to_session(&vehicle.device, VLC, "VLC", Play);
    assert_same_controls(&controls, &[to_track(Binding(1), Play), vlc]);
    assert!(vehicle.media.paused().is_empty());
    assert!(vehicle.disk.saved().is_empty());
}

#[test]
fn the_sessions_paused_by_the_vehicle_survive_a_reconnect_and_a_restart() {
    let mut vehicle = two_playing_one_paused();
    paused_by_the_vehicle(&mut vehicle);
    let disk = vehicle.disk.clone();
    drop(vehicle);

    let mut restarted = Vehicle::reading(disk);
    restarted
        .device
        .plays(VLC, "VLC", "Cape Horn Lights", Paused);
    restarted
        .device
        .plays(PODCASTS, "AntennaPod", "Episode 214", Paused);
    restarted
        .device
        .send_track(Binding(7), RADIO, "Radio Patagonia", Paused);
    let controls = restarted.press(Play);

    let vlc = to_session(&restarted.device, VLC, "VLC", Play);
    assert_same_controls(&controls, &[to_track(Binding(7), Play), vlc]);
}

#[test]
fn stopping_to_follow_the_sessions_keeps_the_sessions_paused_by_the_vehicle() {
    let mut vehicle = two_playing_one_paused();
    paused_by_the_vehicle(&mut vehicle);
    vehicle.media.stop_following();
    vehicle.device = crate::world::Device::new();

    vehicle.follow();

    assert_eq!(
        vehicle.media.paused(),
        &BTreeSet::from([session_key(VLC, "VLC"), track_key(RADIO)])
    );
}

#[test]
fn with_nothing_paused_by_the_vehicle_play_goes_to_the_shown_session() {
    let mut vehicle = Vehicle::new();
    vehicle.device.plays(VLC, "VLC", "Cape Horn Lights", Paused);
    vehicle.follow();
    vehicle
        .device
        .plays(PODCASTS, "AntennaPod", "Episode 214", Paused);

    let controls = vehicle.press(Play);

    assert_eq!(
        controls,
        [to_session(&vehicle.device, PODCASTS, "AntennaPod", Play)]
    );
}

#[test]
fn with_no_session_the_vehicle_paused_still_there_play_clears_stale_paused_and_plays_shown() {
    let mut vehicle = two_playing_one_paused();
    paused_by_the_vehicle(&mut vehicle);
    vehicle.media.stop_following();
    vehicle.device = crate::world::Device::new();
    vehicle
        .device
        .plays(PODCASTS, "AntennaPod", "Episode 214", Paused);

    let controls = vehicle.press(Play);

    assert_eq!(
        controls,
        [to_session(&vehicle.device, PODCASTS, "AntennaPod", Play)]
    );
    assert!(vehicle.media.paused().is_empty());
    assert!(vehicle.disk.saved().is_empty());
}

#[test]
fn with_no_candidates_yet_after_disconnect_play_preserves_paused_sessions() {
    let mut vehicle = two_playing_one_paused();
    paused_by_the_vehicle(&mut vehicle);
    vehicle.disconnect();
    vehicle.reconnect();

    let controls = vehicle.press(Play);

    let paused = BTreeSet::from([session_key(VLC, "VLC"), track_key(RADIO)]);
    assert_eq!(controls, []);
    assert_eq!(vehicle.media.paused(), &paused);
    assert_eq!(vehicle.disk.saved(), paused);
}

#[test]
fn with_a_paused_session_still_present_without_play_action_play_starts_no_other_session() {
    let mut vehicle = two_playing_one_paused();
    paused_by_the_vehicle(&mut vehicle);
    vehicle.media.stop_following();
    vehicle.device = crate::world::Device::new();
    let vlc = vehicle.device.follow(VLC, "VLC");
    vehicle
        .device
        .sessions
        .apply(DeviceSessionChange::Playback {
            session: vlc,
            playback: Some(offering(Paused, &[SkipToNext])),
        });
    vehicle
        .device
        .plays(PODCASTS, "AntennaPod", "Episode 214", Paused);

    let controls = vehicle.press(Play);

    let paused = BTreeSet::from([session_key(VLC, "VLC"), track_key(RADIO)]);
    assert_eq!(controls, []);
    assert_eq!(vehicle.media.paused(), &paused);
    assert_eq!(vehicle.disk.saved(), paused);
}

#[test]
fn sessions_paused_by_the_vehicle_survive_a_disconnect_and_resume_after_the_reconnect() {
    let mut vehicle = two_playing_one_paused();
    paused_by_the_vehicle(&mut vehicle);
    vehicle.follow();
    let paused = BTreeSet::from([session_key(VLC, "VLC"), track_key(RADIO)]);

    vehicle.disconnect();

    assert_eq!(vehicle.media.paused(), &paused);
    assert_eq!(vehicle.disk.saved(), paused);

    vehicle.reconnect();
    vehicle
        .device
        .send_track(Binding(3), RADIO, "Radio Patagonia", Paused);
    vehicle.device.plays(VLC, "VLC", "Cape Horn Lights", Paused);
    vehicle
        .device
        .plays(PODCASTS, "AntennaPod", "Episode 214", Paused);
    let controls = vehicle.press(Play);

    let vlc = to_session(&vehicle.device, VLC, "VLC", Play);
    assert_same_controls(&controls, &[to_track(Binding(3), Play), vlc]);
    assert!(vehicle.disk.saved().is_empty());
}

#[test]
fn a_session_paused_by_the_vehicle_that_plays_again_leaves_the_paused_sessions() {
    let mut vehicle = two_playing_one_paused();
    paused_by_the_vehicle(&mut vehicle);
    vehicle.follow();
    vehicle.device.set_state(VLC, "VLC", Playing);

    vehicle.follow();

    assert_eq!(vehicle.media.paused(), &BTreeSet::from([track_key(RADIO)]));
    assert_eq!(vehicle.disk.saved(), BTreeSet::from([track_key(RADIO)]));
}

#[test]
fn a_session_paused_by_the_vehicle_that_ends_leaves_the_paused_sessions() {
    let mut vehicle = two_playing_one_paused();
    paused_by_the_vehicle(&mut vehicle);
    vehicle.follow();
    vehicle.device.end(VLC, "VLC");

    let controls = vehicle.press(Play);

    assert_eq!(controls, [to_track(Binding(1), Play)]);
    assert!(vehicle.media.paused().is_empty());
}

#[test]
fn play_pause_pauses_while_a_session_plays_and_resumes_after() {
    let mut vehicle = two_playing_one_paused();

    let paused = vehicle.press(PlayPause);
    vehicle.device.set_state(VLC, "VLC", Paused);
    vehicle
        .device
        .send_track(Binding(1), RADIO, "Radio Patagonia", Paused);
    let resumed = vehicle.press(PlayPause);

    let vlc = |action| to_session(&vehicle.device, VLC, "VLC", action);
    assert_same_controls(&paused, &[to_track(Binding(1), Pause), vlc(Pause)]);
    assert_same_controls(&resumed, &[to_track(Binding(1), Play), vlc(Play)]);
}

#[test]
fn a_failed_save_keeps_the_sessions_paused_by_the_vehicle_for_this_run() {
    let disk = Disk::default();
    disk.refuse_saves();
    let mut vehicle = Vehicle::reading(disk);
    vehicle
        .device
        .plays(VLC, "VLC", "Cape Horn Lights", Playing);
    vehicle.follow();
    let candidates = vehicle.device.candidates();
    let entries = vehicle.media.entries(&candidates);

    let commanded = vehicle.media.command(Pause, &entries);

    assert!(commanded.saved.is_err());
    assert_eq!(commanded.controls.len(), 1);
    assert_eq!(
        vehicle.media.paused(),
        &BTreeSet::from([session_key(VLC, "VLC")])
    );
}

#[test]
fn skip_rewind_and_fast_forward_go_to_the_shown_session_only() {
    for wanted in [SkipToNext, SkipToPrevious, FastForward, Rewind] {
        let mut vehicle = Vehicle::new();
        vehicle
            .device
            .plays(PODCASTS, "AntennaPod", "Episode 214", Playing);
        vehicle.follow();
        vehicle
            .device
            .plays(VLC, "VLC", "Cape Horn Lights", Playing);

        let controls = vehicle.press(wanted);

        assert_eq!(
            controls,
            [to_session(&vehicle.device, VLC, "VLC", wanted)],
            "{wanted:?}"
        );
    }
}

#[test]
fn an_action_the_shown_session_does_not_offer_is_not_sent() {
    let mut vehicle = Vehicle::new();
    let session = vehicle.device.follow(VLC, "VLC");
    vehicle
        .device
        .sessions
        .apply(DeviceSessionChange::Playback {
            session,
            playback: Some(offering(Paused, &[Play, Pause])),
        });

    for wanted in [SkipToNext, SkipToPrevious, FastForward, Rewind] {
        assert_eq!(vehicle.press(wanted), Vec::new(), "{wanted:?}");
    }
    assert_eq!(
        vehicle.press(Play),
        [to_session(&vehicle.device, VLC, "VLC", Play)]
    );
}

#[test]
fn a_playing_session_that_offers_no_pause_is_neither_paused_nor_kept() {
    let mut vehicle = Vehicle::new();
    let session = vehicle.device.follow(VLC, "VLC");
    vehicle
        .device
        .sessions
        .apply(DeviceSessionChange::Playback {
            session,
            playback: Some(offering(Playing, &[SkipToNext])),
        });

    assert_eq!(vehicle.press(Pause), Vec::new());
    assert!(vehicle.media.paused().is_empty());
}

#[test]
fn a_session_that_offers_one_toggle_gets_it_for_every_play_and_pause_key() {
    for (pause, play) in [(Pause, Play), (PlayPause, PlayPause)] {
        let mut toggled = Vehicle::new();
        let session = toggled.device.follow(VLC, "VLC");
        toggled
            .device
            .sessions
            .apply(DeviceSessionChange::Playback {
                session,
                playback: Some(offering(Playing, &[PlayPause])),
            });

        assert_eq!(
            toggled.press(pause),
            [to_session(&toggled.device, VLC, "VLC", Pause)],
            "{pause:?}"
        );
        toggled
            .device
            .sessions
            .apply(DeviceSessionChange::Playback {
                session,
                playback: Some(offering(Paused, &[PlayPause])),
            });

        assert_eq!(
            toggled.press(play),
            [to_session(&toggled.device, VLC, "VLC", Play)],
            "{play:?}"
        );
    }
}

#[test]
fn vehicle_pause_reaches_playing_sessions_of_a_package_whose_paused_sdk_track_is_shown() {
    let mut vehicle = Vehicle::new();
    vehicle.device.plays(VLC, "handed", "Handed", Playing);
    vehicle.device.hand(VLC, "handed");
    vehicle.device.plays(VLC, "VLC", "Listed", Playing);
    vehicle.device.send_track(Binding(1), VLC, "Track", Paused);

    let controls = vehicle.press(Pause);

    let handed = to_session(&vehicle.device, VLC, "handed", Pause);
    let listed = to_session(&vehicle.device, VLC, "VLC", Pause);
    assert_same_controls(&controls, &[handed, listed]);
    let paused = BTreeSet::from([session_key(VLC, "handed"), session_key(VLC, "VLC")]);
    assert_eq!(vehicle.media.paused(), &paused);

    vehicle.device.set_state(VLC, "handed", Paused);
    vehicle.device.set_state(VLC, "VLC", Paused);
    let controls = vehicle.press(Play);

    let handed = to_session(&vehicle.device, VLC, "handed", Play);
    let listed = to_session(&vehicle.device, VLC, "VLC", Play);
    assert_same_controls(&controls, &[handed, listed]);
}

#[test]
fn command_shown_plays_the_shown_session_while_another_session_is_paused_by_the_vehicle() {
    let mut vehicle = two_playing_one_paused();
    paused_by_the_vehicle(&mut vehicle);
    vehicle.media.stop_following();
    vehicle.device = crate::world::Device::new();
    let vlc = vehicle.device.follow(VLC, "VLC");
    vehicle
        .device
        .sessions
        .apply(DeviceSessionChange::Playback {
            session: vlc,
            playback: Some(offering(Paused, &[SkipToNext])),
        });
    vehicle.follow();
    vehicle
        .device
        .plays(PODCASTS, "AntennaPod", "Episode 214", Paused);

    let tapped = vehicle.tap_shown(TransportAction::Play);

    assert_eq!(
        tapped,
        Some(to_session(&vehicle.device, PODCASTS, "AntennaPod", Play))
    );
}

#[test]
fn command_shown_controls_the_shown_session_for_transport_actions() {
    let mut vehicle = Vehicle::new();
    assert_eq!(vehicle.tap_shown(TransportAction::Play), None);

    vehicle
        .device
        .plays(VLC, "VLC", "Cape Horn Lights", Playing);

    for (wanted, sent) in [
        (TransportAction::Pause, Pause),
        (TransportAction::Play, Play),
        (TransportAction::Next, SkipToNext),
        (TransportAction::Previous, SkipToPrevious),
    ] {
        assert_eq!(
            vehicle.tap_shown(wanted),
            Some(to_session(&vehicle.device, VLC, "VLC", sent)),
            "{wanted:?}"
        );
    }
}

#[test]
fn command_shown_resolves_play_pause_device_sessions_and_drops_unoffered() {
    let mut vehicle = Vehicle::new();
    let session = vehicle.device.follow(VLC, "VLC");
    vehicle
        .device
        .sessions
        .apply(DeviceSessionChange::Playback {
            session,
            playback: Some(offering(Paused, &[PlayPause])),
        });

    assert_eq!(
        vehicle.tap_shown(TransportAction::Play),
        Some(to_session(&vehicle.device, VLC, "VLC", Play))
    );
    assert_eq!(vehicle.tap_shown(TransportAction::Pause), None);
    assert_eq!(vehicle.tap_shown(TransportAction::Next), None);

    vehicle
        .device
        .sessions
        .apply(DeviceSessionChange::Playback {
            session,
            playback: Some(offering(Playing, &[PlayPause])),
        });

    assert_eq!(
        vehicle.tap_shown(TransportAction::Pause),
        Some(to_session(&vehicle.device, VLC, "VLC", Pause))
    );
    assert_eq!(vehicle.tap_shown(TransportAction::Play), None);
}
