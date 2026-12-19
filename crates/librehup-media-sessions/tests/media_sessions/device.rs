// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use librehup_media_core::PlaybackState::{Paused, Playing};
use librehup_media_core::{NowPlaying, PlaybackState, Progress};
use librehup_media_sessions::{
    Candidate, DeviceSessionChange, PlaybackPosition, SessionMetadata, SessionPlayback,
};

use crate::world::{Binding, Device, PODCASTS, VLC, in_state, source_app, titled};

fn only_candidate(
    device: &Device,
) -> Option<(Option<PlaybackState>, Option<String>, Option<Progress>)> {
    let candidates: Vec<Candidate<'_, Binding>> = device.candidates();
    assert!(candidates.len() <= 1, "{candidates:?}");
    let NowPlaying::Loaded { state, media, .. } = candidates.first()?.playing() else {
        panic!("a candidate without media");
    };
    Some((state, media.title.clone(), media.progress))
}

#[test]
fn a_followed_session_without_metadata_or_playback_is_no_candidate() {
    let mut device = Device::new();
    let _followed = device.follow(VLC, "VLC");

    assert_eq!(only_candidate(&device), None);
}

#[test]
fn a_session_with_playback_but_no_metadata_plays_without_a_title() {
    let mut device = Device::new();
    let _followed = device.follow(VLC, "VLC");
    device.set_state(VLC, "VLC", Playing);

    assert_eq!(only_candidate(&device), Some((Some(Playing), None, None)));
}

#[test]
fn a_session_with_metadata_but_no_playback_is_in_no_state() {
    let mut device = Device::new();
    let session = device.follow(VLC, "VLC");
    device.sessions.apply(DeviceSessionChange::Metadata {
        session,
        metadata: Some(titled("Cape Horn Lights")),
    });

    assert_eq!(
        only_candidate(&device),
        Some((None, Some("Cape Horn Lights".to_owned()), None))
    );
}

#[test]
fn the_progress_joins_the_duration_of_the_metadata_with_the_position_of_the_playback() {
    let mut device = Device::new();
    let session = device.follow(VLC, "VLC");
    let position = PlaybackPosition {
        elapsed: Duration::from_secs(102),
        taken_at: Duration::from_secs(5000),
        speed: 1.0,
    };
    device.sessions.apply(DeviceSessionChange::Playback {
        session,
        playback: Some(SessionPlayback {
            position: Some(position),
            ..in_state(Playing)
        }),
    });
    let duration = Duration::from_secs(245);
    device.sessions.apply(DeviceSessionChange::Metadata {
        session,
        metadata: Some(SessionMetadata {
            duration: Some(duration),
            ..titled("Cape Horn Lights")
        }),
    });

    let progress = only_candidate(&device).and_then(|(_, _, progress)| progress);

    assert_eq!(
        progress,
        Progress::new(
            duration,
            position.elapsed,
            position.taken_at,
            position.speed
        )
    );
}

#[test]
fn a_new_playback_without_a_position_drops_the_progress() {
    let mut device = Device::new();
    let session = device.follow(VLC, "VLC");
    device.sessions.apply(DeviceSessionChange::Metadata {
        session,
        metadata: Some(SessionMetadata {
            duration: Some(Duration::from_secs(245)),
            ..titled("Cape Horn Lights")
        }),
    });
    let position = PlaybackPosition {
        elapsed: Duration::from_secs(1),
        taken_at: Duration::from_secs(1),
        speed: 1.0,
    };
    device.sessions.apply(DeviceSessionChange::Playback {
        session,
        playback: Some(SessionPlayback {
            position: Some(position),
            ..in_state(Playing)
        }),
    });

    device.set_state(VLC, "VLC", Paused);

    let progress = only_candidate(&device).and_then(|(_, _, progress)| progress);
    assert_eq!(progress, None);
}

#[test]
fn an_ended_session_is_no_candidate() {
    let mut device = Device::new();
    device.plays(VLC, "VLC", "Cape Horn Lights", Playing);

    device.end(VLC, "VLC");

    assert_eq!(only_candidate(&device), None);
}

#[test]
fn a_session_names_the_app_it_was_followed_with() {
    let mut device = Device::new();
    device.plays(VLC, "VLC", "Cape Horn Lights", Playing);

    let candidates: Vec<Candidate<'_, Binding>> = device.candidates();
    let sources: Vec<_> = (candidates.iter())
        .map(|candidate| match candidate.playing() {
            NowPlaying::Loaded { source, .. } => source.clone(),
            NowPlaying::NoMedia => panic!("a candidate without media"),
        })
        .collect();
    assert_eq!(sources, [source_app(VLC)]);
}

#[test]
fn a_change_of_a_session_not_followed_changes_nothing() {
    let mut device = Device::new();
    let session = device.follow(VLC, "VLC");
    device.sessions.apply(DeviceSessionChange::Ended(session));

    device.sessions.apply(DeviceSessionChange::Playback {
        session,
        playback: Some(in_state(Playing)),
    });

    assert_eq!(only_candidate(&device), None);
}

#[test]
fn changes_sent_by_an_earlier_following_change_nothing() {
    let mut device = Device::new();
    let earlier = device.follow(VLC, "VLC");
    device.follow_again();

    device.sessions.apply(DeviceSessionChange::Followed {
        session: earlier,
        source: source_app(VLC),
        tag: librehup_media_sessions::SessionTag::new("VLC"),
    });
    device.sessions.apply(DeviceSessionChange::Playback {
        session: earlier,
        playback: Some(in_state(Playing)),
    });

    assert_eq!(only_candidate(&device), None);
}

#[test]
fn a_session_of_the_current_following_never_matches_one_of_an_earlier_following() {
    let mut device = Device::new();
    let earlier = device.follow(VLC, "VLC");
    device.follow_again();
    device.plays(PODCASTS, "AntennaPod", "Episode 214", Playing);
    let current = device.session(PODCASTS, "AntennaPod");

    device.sessions.apply(DeviceSessionChange::Ended(earlier));

    assert_eq!(current.number(), earlier.number());
    assert_ne!(current, earlier);
    assert_eq!(
        only_candidate(&device),
        Some((Some(Playing), Some("Episode 214".to_owned()), None))
    );
}

#[test]
fn no_change_is_taken_once_the_following_stopped() {
    let mut device = Device::new();
    device.plays(VLC, "VLC", "Cape Horn Lights", Playing);
    let session = device.session(VLC, "VLC");

    device.sessions.stop_following();
    device.sessions.apply(DeviceSessionChange::Followed {
        session,
        source: source_app(VLC),
        tag: librehup_media_sessions::SessionTag::new("VLC"),
    });
    device.sessions.apply(DeviceSessionChange::Playback {
        session,
        playback: Some(in_state(Playing)),
    });

    assert_eq!(only_candidate(&device), None);
}
