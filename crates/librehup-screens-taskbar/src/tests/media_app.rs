// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_media_core::PlaybackState;
use librehup_settings_core::TaskbarEdge;

use super::{EVERY_KEY, PLACEMENTS, Shown, TestResult, Track, image, taskbar};
use crate::part::Part;
use crate::{BackButton, MediaApp, TaskbarAction};

fn track(app: MediaApp) -> Track<'static> {
    Track {
        title: Some("Track"),
        state: Some(PlaybackState::Playing),
        offered: &EVERY_KEY,
        cover: Some(image()),
        app_icon: None,
        app,
    }
}

#[test]
fn a_tap_on_the_cover_or_the_title_opens_an_app_that_opens_full_screen() -> TestResult {
    for placement in PLACEMENTS {
        let media = track(MediaApp::OpensFullScreen).shown();
        let mut shown = Shown::new(placement, taskbar(media, BackButton::Hidden)?)?;

        assert_eq!(
            shown.tap(Part::IdentityDisc)?,
            [TaskbarAction::OpenMediaApp],
            "{placement:?}"
        );
        if placement.0 == TaskbarEdge::Bottom {
            assert_eq!(
                shown.tap(Part::Title)?,
                [TaskbarAction::OpenMediaApp],
                "{placement:?}"
            );
        }
    }
    Ok(())
}

#[test]
fn a_tap_on_the_cover_of_an_app_that_stays_on_the_device_sends_nothing() -> TestResult {
    for placement in PLACEMENTS {
        let media = track(MediaApp::StaysOnDevice).shown();
        let mut shown = Shown::new(placement, taskbar(media, BackButton::Hidden)?)?;

        assert_eq!(shown.tap(Part::IdentityDisc)?, [], "{placement:?}");
        assert!(shown.composes(Part::PlayPause), "{placement:?}");
    }
    Ok(())
}

#[test]
fn the_media_app_button_is_named_after_the_app() -> TestResult {
    let media = track(MediaApp::OpensFullScreen).shown();
    let placement = (TaskbarEdge::Bottom, librehup_settings_core::Side::Left);
    let shown = Shown::new(placement, taskbar(media, BackButton::Hidden)?)?;
    let bounds = shown.bounds(Part::MediaApp)?;
    let nodes = shown.screen.view().accessibility().nodes.values();
    let name = (nodes.filter(|node| node.bounds == bounds)).find_map(|node| node.name.clone());
    assert_eq!(name.as_deref(), Some("Open VLC"));
    Ok(())
}
