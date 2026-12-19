// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeSet;

use librehup_media_core::{
    Media, MediaAction, NowPlaying, PackageName, PlaybackState, Player, SourceApp,
};

fn music() -> SourceApp {
    SourceApp {
        package: PackageName::new("org.example.music"),
        label: "Music".to_owned(),
        icon: None,
    }
}

fn media() -> Media {
    Media {
        title: Some("Example Song".to_owned()),
        artist: None,
        album: None,
        cover: None,
        progress: None,
    }
}

#[test]
fn a_state_is_active_while_the_track_plays_or_is_on_its_way_to_playing() {
    let states = [
        (PlaybackState::Playing, true),
        (PlaybackState::Buffering, true),
        (PlaybackState::Connecting, true),
        (PlaybackState::SkippingToPrevious, true),
        (PlaybackState::SkippingToNext, true),
        (PlaybackState::Paused, false),
        (PlaybackState::Stopped, false),
        (PlaybackState::Error, false),
    ];

    for (state, active) in states {
        assert_eq!(state.is_active(), active, "{state:?}");
    }
}

#[test]
fn a_player_is_active_only_with_media_in_an_active_state() {
    let loaded = |state| Player::Loaded {
        state,
        media: media(),
    };

    assert!(loaded(Some(PlaybackState::Buffering)).is_active());
    assert!(!loaded(Some(PlaybackState::Paused)).is_active());
    assert!(!loaded(None).is_active());
    assert!(!Player::NoMedia.is_active());
}

#[test]
fn a_player_without_media_plays_no_media() {
    let actions = BTreeSet::from([MediaAction::Play]);

    assert!(matches!(
        NowPlaying::of(&Player::NoMedia, &actions, &music()),
        NowPlaying::NoMedia
    ));
}

#[test]
fn a_loaded_player_plays_its_media_in_its_state_with_the_keys_and_the_name_of_the_app() {
    let actions = BTreeSet::from([MediaAction::Pause, MediaAction::SkipToNext]);
    let player = Player::Loaded {
        state: Some(PlaybackState::Buffering),
        media: media(),
    };
    let music = music();

    let NowPlaying::Loaded {
        state,
        media,
        actions: offered,
        source,
    } = NowPlaying::of(&player, &actions, &music)
    else {
        panic!("no media in {player:?}");
    };
    assert_eq!(state, Some(PlaybackState::Buffering));
    assert_eq!(media.title.as_deref(), Some("Example Song"));
    assert_eq!(offered, &actions);
    assert_eq!(source, &music);
}
