// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeSet;

use lavashell_core::prelude::Image;
use librehup_media_core::{MediaAction, NowPlaying, PlaybackState};

use super::{Track, image, loaded};
use crate::{Identity, MediaApp, ShownTrack};

fn showing(title: Option<&str>, cover: Option<Image>, app_icon: Option<Image>) -> ShownTrack {
    let track = Track {
        title,
        state: Some(PlaybackState::Playing),
        offered: &[],
        cover,
        app_icon,
        app: MediaApp::StaysOnDevice,
    };
    track
        .shown()
        .unwrap_or_else(|| panic!("a loaded track shows nothing"))
}

#[test]
fn no_media_shows_no_track() {
    assert_eq!(
        ShownTrack::of(
            NowPlaying::NoMedia,
            Some(image()),
            Some(image()),
            MediaApp::OpensFullScreen
        ),
        None
    );
}

#[test]
fn a_loaded_track_shows_its_title_artist_state_keys_and_cover() {
    let offered = [MediaAction::PlayPause, MediaAction::SkipToNext];
    let cover = image();

    let track = loaded(Some(PlaybackState::Stopped), &offered, Some(cover.clone()));

    let track = track.unwrap_or_else(|| panic!("a loaded track shows nothing"));
    assert_eq!(track.title, "Track");
    assert_eq!(track.artist.as_deref(), Some("Artist"));
    assert_eq!(track.state, Some(PlaybackState::Stopped));
    assert_eq!(track.actions, BTreeSet::from(offered));
    assert_eq!(track.identity, Identity::Cover(cover));
}

#[test]
fn a_track_without_a_cover_shows_the_icon_of_its_app() {
    let icon = image();

    let track = showing(Some("Track"), None, Some(icon.clone()));

    assert_eq!(track.identity, Identity::AppIcon(icon));
}

#[test]
fn a_cover_is_shown_before_the_icon_of_the_app() {
    let cover = image();

    let track = showing(Some("Track"), Some(cover.clone()), Some(image()));

    assert_eq!(track.identity, Identity::Cover(cover));
}

#[test]
fn a_track_without_a_cover_or_an_app_icon_shows_the_music_glyph() {
    let track = showing(Some("Track"), None, None);

    assert_eq!(track.identity, Identity::MusicGlyph);
}

#[test]
fn a_track_without_a_title_shows_the_name_of_its_app() {
    let track = showing(None, None, None);

    assert_eq!(track.title, "VLC");
}
