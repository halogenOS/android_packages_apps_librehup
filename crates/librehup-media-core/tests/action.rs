// SPDX-License-Identifier: GPL-3.0-only
use librehup_media_core::{Media, MediaAction, NowPlaying, PackageName, PlaybackState, SourceApp};

const TRANSPORT: [MediaAction; 4] = [
    MediaAction::Play,
    MediaAction::Pause,
    MediaAction::SkipToNext,
    MediaAction::SkipToPrevious,
];

fn media() -> Media {
    Media {
        title: Some("Example Song".to_owned()),
        artist: None,
        album: None,
        cover: None,
        progress: None,
    }
}

fn sent(
    state: Option<PlaybackState>,
    offered: &[MediaAction],
    wanted: MediaAction,
) -> Option<MediaAction> {
    let media = media();
    let actions = offered.iter().copied().collect();
    let source = SourceApp {
        package: PackageName::new("org.example.music"),
        label: "Music".to_owned(),
        icon: None,
    };
    NowPlaying::Loaded {
        state,
        media: &media,
        actions: &actions,
        source: &source,
    }
    .action(wanted)
}

#[test]
fn the_pause_tap_or_the_play_pause_key_pauses_a_playing_track() {
    let playing = Some(PlaybackState::Playing);

    for wanted in [MediaAction::Pause, MediaAction::PlayPause] {
        assert_eq!(
            sent(playing, &TRANSPORT, wanted),
            Some(MediaAction::Pause),
            "{wanted:?}"
        );
    }
}

#[test]
fn the_play_tap_or_the_play_pause_key_plays_a_paused_track() {
    let paused = Some(PlaybackState::Paused);

    for wanted in [MediaAction::Play, MediaAction::PlayPause] {
        assert_eq!(
            sent(paused, &TRANSPORT, wanted),
            Some(MediaAction::Play),
            "{wanted:?}"
        );
    }
}

#[test]
fn next_and_previous_skip_in_either_direction() {
    let playing = Some(PlaybackState::Playing);

    for wanted in [MediaAction::SkipToNext, MediaAction::SkipToPrevious] {
        assert_eq!(sent(playing, &TRANSPORT, wanted), Some(wanted));
    }
}

#[test]
fn an_action_that_the_app_does_not_offer_sends_nothing() {
    let without_previous = [
        MediaAction::Play,
        MediaAction::Pause,
        MediaAction::SkipToNext,
    ];

    assert_eq!(
        sent(
            Some(PlaybackState::Playing),
            &without_previous,
            MediaAction::SkipToPrevious
        ),
        None
    );
    assert_eq!(
        sent(Some(PlaybackState::Playing), &[], MediaAction::PlayPause),
        None
    );
}

#[test]
fn the_play_pause_key_of_an_app_is_sent_for_play_pause_in_any_state() {
    for state in [Some(PlaybackState::Playing), Some(PlaybackState::Paused)] {
        assert_eq!(
            sent(state, &[MediaAction::PlayPause], MediaAction::PlayPause),
            Some(MediaAction::PlayPause),
            "{state:?}"
        );
    }
}

#[test]
fn the_play_pause_key_of_an_app_stands_in_for_play_or_pause_only_toward_the_wanted_state() {
    let playing = Some(PlaybackState::Playing);
    let paused = Some(PlaybackState::Paused);
    let requests = [
        (paused, MediaAction::Play, Some(MediaAction::PlayPause)),
        (playing, MediaAction::Pause, Some(MediaAction::PlayPause)),
        (playing, MediaAction::Play, None),
        (paused, MediaAction::Pause, None),
    ];

    for (state, wanted, expected) in requests {
        assert_eq!(
            sent(state, &[MediaAction::PlayPause], wanted),
            expected,
            "{wanted:?} in {state:?}"
        );
    }
}

#[test]
fn the_play_pause_key_pauses_an_active_track_and_plays_any_other() {
    let states = [
        (Some(PlaybackState::Buffering), MediaAction::Pause),
        (Some(PlaybackState::SkippingToNext), MediaAction::Pause),
        (Some(PlaybackState::Stopped), MediaAction::Play),
        (Some(PlaybackState::Error), MediaAction::Play),
        (None, MediaAction::Play),
    ];

    for (state, expected) in states {
        assert_eq!(
            sent(state, &TRANSPORT, MediaAction::PlayPause),
            Some(expected),
            "{state:?}"
        );
    }
}

#[test]
fn the_play_pause_key_sends_nothing_when_the_toggled_action_is_not_offered() {
    assert_eq!(
        sent(
            Some(PlaybackState::Playing),
            &[MediaAction::Play],
            MediaAction::PlayPause
        ),
        None
    );
}

#[test]
fn without_media_the_wanted_action_is_sent_as_it_is() {
    for wanted in [MediaAction::PlayPause, MediaAction::SkipToPrevious] {
        assert_eq!(NowPlaying::NoMedia.action(wanted), Some(wanted));
    }
}
