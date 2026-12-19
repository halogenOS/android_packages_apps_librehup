// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeSet;
use std::time::Duration;

use librehup_media_core::{Media, MediaAction, PlaybackState, Player, Progress};

use crate::{HostedTrack, SentMedia, SentProgress, SentState, SentTrack};

fn media(title: Option<&str>, progress: Option<SentProgress>) -> SentMedia {
    SentMedia {
        title: title.map(str::to_owned),
        artist: Some("Example Artist".to_owned()),
        album: None,
        cover: None,
        progress,
    }
}

fn progress(position_ms: i64, speed: f32) -> SentProgress {
    SentProgress {
        duration_ms: 180_000,
        position_ms,
        taken_at_ms: 5_000,
        speed,
    }
}

fn hosted(state: SentState, media: Option<SentMedia>) -> HostedTrack {
    HostedTrack::from(SentTrack {
        state,
        media,
        actions: BTreeSet::from([MediaAction::Play, MediaAction::SkipToNext]),
    })
}

fn loaded(track: &HostedTrack) -> Option<(Option<PlaybackState>, &Media)> {
    match &track.player {
        Player::Loaded { state, media } => Some((*state, media)),
        Player::NoMedia => None,
    }
}

#[test]
fn a_track_with_a_title_and_a_state_is_loaded_with_its_keys() {
    let track = hosted(
        SentState::Playback(PlaybackState::Playing),
        Some(media(Some("Example Song"), None)),
    );

    let (state, media) = loaded(&track).unwrap_or_else(|| panic!("no media in {track:?}"));
    assert_eq!(state, Some(PlaybackState::Playing));
    assert_eq!(media.title.as_deref(), Some("Example Song"));
    assert_eq!(media.artist.as_deref(), Some("Example Artist"));
    assert_eq!(
        track.actions,
        BTreeSet::from([MediaAction::Play, MediaAction::SkipToNext])
    );
}

#[test]
fn the_no_media_state_has_no_media_even_with_media_sent() {
    let track = hosted(SentState::NoMedia, Some(media(Some("Example Song"), None)));

    assert!(matches!(track.player, Player::NoMedia));
}

#[test]
fn media_without_a_title_is_loaded_without_a_title() {
    let track = hosted(
        SentState::Playback(PlaybackState::Paused),
        Some(media(None, None)),
    );

    let Player::Loaded { media, .. } = track.player else {
        panic!("media without a title is not loaded");
    };
    assert_eq!(media.title, None);
}

#[test]
fn a_state_without_media_is_no_media() {
    let track = hosted(SentState::Playback(PlaybackState::Playing), None);

    assert!(matches!(track.player, Player::NoMedia));
}

#[test]
fn an_unknown_state_keeps_the_media_with_an_unknown_state() {
    let track = hosted(SentState::Unknown, Some(media(Some("Example Song"), None)));

    let (state, media) = loaded(&track).unwrap_or_else(|| panic!("no media in {track:?}"));
    assert_eq!(state, None);
    assert_eq!(media.title.as_deref(), Some("Example Song"));
}

#[test]
fn a_progress_is_read_in_milliseconds() {
    let track = hosted(
        SentState::Playback(PlaybackState::Playing),
        Some(media(Some("Example Song"), Some(progress(42_000, 1.0)))),
    );

    let (_, media) = loaded(&track).unwrap_or_else(|| panic!("no media in {track:?}"));
    assert_eq!(
        media.progress,
        Progress::new(
            Duration::from_secs(180),
            Duration::from_secs(42),
            Duration::from_secs(5),
            1.0
        )
    );
}

#[test]
fn a_progress_with_a_negative_time_or_a_speed_that_is_not_finite_is_no_progress() {
    for sent in [
        progress(-1, 1.0),
        progress(42_000, f32::NAN),
        progress(42_000, f32::INFINITY),
    ] {
        let track = hosted(
            SentState::Playback(PlaybackState::Playing),
            Some(media(Some("Example Song"), Some(sent))),
        );

        let (_, media) = loaded(&track).unwrap_or_else(|| panic!("no media in {track:?}"));
        assert_eq!(media.progress, None, "for {sent:?}");
    }
}
