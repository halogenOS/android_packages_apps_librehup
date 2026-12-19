// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::{Dp, DrawCommand, Icon, Point, Rect, Segment};
use lavashell_lucide as lucide;
use librehup_media_core::{MediaAction, NowPlaying, PlaybackState, TransportAction};
use librehup_settings_core::{Side, TaskbarEdge};

use super::{
    EVERY_KEY, PLACEMENTS, Shown, TestResult, Track, VEHICLE, image, loaded, playing, settings,
    taskbar,
};
use crate::part::Part;
use crate::{
    BackButton, LauncherButton, MediaApp, ScreenEdge, ShownTrack, TaskbarAction, TaskbarDock,
};

#[test]
fn taps_on_every_button_send_its_action() -> TestResult {
    for placement in PLACEMENTS {
        let media = playing(&EVERY_KEY);
        let mut shown = Shown::new(placement, taskbar(media, BackButton::Shown)?)?;
        let mut taps = vec![
            (Part::Back, TaskbarAction::Back),
            (
                Part::Launcher,
                TaskbarAction::Launcher(LauncherButton::ShowLauncher),
            ),
            (
                Part::PlayPause,
                TaskbarAction::Media(TransportAction::Pause),
            ),
        ];
        if placement.0 == TaskbarEdge::Bottom {
            taps.extend([
                (
                    Part::Previous,
                    TaskbarAction::Media(TransportAction::Previous),
                ),
                (Part::Next, TaskbarAction::Media(TransportAction::Next)),
            ]);
        }
        for (part, action) in taps {
            assert_eq!(shown.tap(part)?, [action], "{part:?} in {placement:?}");
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug)]
enum Edges {
    AcrossTheBar,
    AlongTheBar,
}

impl Edges {
    fn just_inside(self, bar: TaskbarEdge, target: Rect) -> [Point; 2] {
        let (centre, nudge) = (target.center(), Dp::new(1.0));
        let vertical = [
            Point::new(centre.x, target.y + nudge),
            Point::new(centre.x, target.y + target.height - nudge),
        ];
        let horizontal = [
            Point::new(target.x + nudge, centre.y),
            Point::new(target.x + target.width - nudge, centre.y),
        ];
        match (self, bar) {
            (Self::AcrossTheBar, TaskbarEdge::Bottom) | (Self::AlongTheBar, TaskbarEdge::Side) => {
                vertical
            }
            (Self::AcrossTheBar, TaskbarEdge::Side) | (Self::AlongTheBar, TaskbarEdge::Bottom) => {
                horizontal
            }
        }
    }
}

#[test]
fn a_tap_on_a_touch_target_beside_its_disc_or_pill_sends_its_action() -> TestResult {
    for placement in PLACEMENTS {
        let media = playing(&EVERY_KEY);
        let mut shown = Shown::new(placement, taskbar(media, BackButton::Shown)?)?;
        let targets = [
            (
                Part::Launcher,
                Part::LauncherDisc,
                Edges::AcrossTheBar,
                TaskbarAction::Launcher(LauncherButton::ShowLauncher),
            ),
            (
                Part::Back,
                Part::BackDisc,
                Edges::AcrossTheBar,
                TaskbarAction::Back,
            ),
            (
                Part::PlayPause,
                Part::PlayPill,
                Edges::AlongTheBar,
                TaskbarAction::Media(TransportAction::Pause),
            ),
        ];
        for (target, visible, edges, action) in targets {
            let drawn = shown.bounds(visible)?;
            for at in edges.just_inside(placement.0, shown.bounds(target)?) {
                assert!(!drawn.contains(at), "{target:?} {placement:?} {at:?}");
                assert_eq!(
                    shown.tap_at(at),
                    std::slice::from_ref(&action),
                    "{target:?} {placement:?} {at:?}"
                );
            }
        }
    }
    Ok(())
}

#[test]
fn play_and_pause_pauses_while_the_track_plays_or_is_on_its_way_to_playing() -> TestResult {
    let states = [
        (Some(PlaybackState::Playing), TransportAction::Pause),
        (Some(PlaybackState::Buffering), TransportAction::Pause),
        (Some(PlaybackState::Connecting), TransportAction::Pause),
        (Some(PlaybackState::SkippingToNext), TransportAction::Pause),
        (
            Some(PlaybackState::SkippingToPrevious),
            TransportAction::Pause,
        ),
        (Some(PlaybackState::Paused), TransportAction::Play),
        (None, TransportAction::Play),
        (Some(PlaybackState::Stopped), TransportAction::Play),
        (Some(PlaybackState::Error), TransportAction::Play),
    ];
    let placement = (TaskbarEdge::Bottom, Side::Left);
    for (state, action) in states {
        let media = loaded(state, &EVERY_KEY, None);
        let mut shown = Shown::new(placement, taskbar(media, BackButton::Hidden)?)?;

        assert!(shown.composes(Part::Title), "{state:?}");
        let sent = shown.tap(Part::PlayPause)?;
        assert_eq!(sent, [TaskbarAction::Media(action)], "{state:?}");
    }
    Ok(())
}

#[test]
fn a_key_that_the_app_does_not_offer_sends_nothing() -> TestResult {
    let media = playing(&[MediaAction::PlayPause]);
    let placement = (TaskbarEdge::Bottom, Side::Left);
    let mut shown = Shown::new(placement, taskbar(media, BackButton::Hidden)?)?;

    assert_eq!(shown.tap(Part::Next)?, []);
    assert_eq!(shown.tap(Part::Previous)?, []);
    let pause = TaskbarAction::Media(TransportAction::Pause);
    assert_eq!(shown.tap(Part::PlayPause)?, [pause]);
    Ok(())
}

#[test]
fn the_media_well_and_back_are_composed_only_while_they_have_something_to_do() -> TestResult {
    for placement in PLACEMENTS {
        let media = ShownTrack::of(NowPlaying::NoMedia, None, None, MediaApp::OpensFullScreen);
        let mut shown = Shown::new(placement, taskbar(media, BackButton::Hidden)?)?;

        for part in [Part::MediaWell, Part::PlayPause, Part::Back] {
            assert!(!shown.composes(part), "{part:?} in {placement:?}");
        }
        assert_eq!(
            shown.tap(Part::Launcher)?,
            [TaskbarAction::Launcher(LauncherButton::ShowLauncher)]
        );
    }
    Ok(())
}

#[test]
fn a_bar_runs_from_the_driver_side_to_the_status() -> TestResult {
    for side in [Side::Left, Side::Right] {
        let media = playing(&EVERY_KEY);
        let placement = (TaskbarEdge::Bottom, side);
        let shown = Shown::new(placement, taskbar(media, BackButton::Shown)?)?;
        let start = |part| shown.bounds(part).map(|bounds| bounds.x);
        let from_driver = [Part::Launcher, Part::Back, Part::MediaWell, Part::Status]
            .map(start)
            .into_iter()
            .collect::<Result<Vec<_>, _>>()?;

        let ordered = from_driver.windows(2).all(|pair| match side {
            Side::Left => pair[0] < pair[1],
            Side::Right => pair[0] > pair[1],
        });
        assert!(ordered, "{side:?}: {from_driver:?}");
    }
    Ok(())
}

#[test]
fn a_rail_runs_from_the_status_at_the_top_to_the_launcher_button_at_the_bottom() -> TestResult {
    let media = playing(&EVERY_KEY);
    let placement = (TaskbarEdge::Side, Side::Left);
    let shown = Shown::new(placement, taskbar(media, BackButton::Shown)?)?;
    let top = |part| shown.bounds(part).map(|bounds| bounds.y);

    assert!(top(Part::Status)? < top(Part::MediaWell)?);
    assert!(top(Part::MediaWell)? < top(Part::Back)?);
    assert!(top(Part::Back)? < top(Part::Launcher)?);
    Ok(())
}

#[test]
fn the_media_well_lies_inside_the_island_and_the_island_inside_the_screen() -> TestResult {
    for placement in PLACEMENTS {
        let media = playing(&EVERY_KEY);
        let shown = Shown::new(placement, taskbar(media, BackButton::Shown)?)?;
        let island = shown.bounds(Part::Island)?;
        let well = shown.bounds(Part::MediaWell)?;

        assert!(
            well.x > island.x && well.y > island.y,
            "{placement:?} {well:?} {island:?}"
        );
        assert!(
            well.x + well.width < island.x + island.width,
            "{placement:?} {well:?} {island:?}"
        );
        assert!(
            well.y + well.height < island.y + island.height,
            "{placement:?}"
        );
        assert!(island.x > Dp::ZERO, "{placement:?}");
        assert!(island.x + island.width < VEHICLE.width, "{placement:?}");
        assert!(island.y + island.height < VEHICLE.height, "{placement:?}");
    }
    Ok(())
}

#[test]
fn the_island_lies_in_the_middle_of_the_depth_that_the_taskbar_covers() -> TestResult {
    for placement in PLACEMENTS {
        let shown = Shown::new(placement, taskbar(None, BackButton::Hidden)?)?;
        let island = shown.bounds(Part::Island)?;
        let edge = settings(placement).screen_edge();
        let covered = edge.covered(TaskbarDock::Floating);
        let (start, breadth, depth) = match edge {
            ScreenEdge::Bottom => (island.y, island.height, covered.bottom),
            ScreenEdge::Left => (island.x, island.width, covered.left),
            ScreenEdge::Right => (island.x, island.width, covered.right),
        };

        assert!(start > Dp::ZERO, "{placement:?}");
        assert_eq!(start + breadth + start, depth, "{placement:?}");
    }
    Ok(())
}

#[test]
fn the_glyphs_and_the_identity_disc_lie_in_the_middle_of_their_parts() -> TestResult {
    let identities = [(None, None), (Some(image()), None), (None, Some(image()))];
    for (placement, (cover, app_icon)) in PLACEMENTS
        .into_iter()
        .flat_map(|at| identities.clone().map(|identity| (at, identity)))
    {
        let media = Track {
            title: Some("Track"),
            state: Some(PlaybackState::Playing),
            offered: &EVERY_KEY,
            cover: cover.clone(),
            app_icon: app_icon.clone(),
            app: MediaApp::OpensFullScreen,
        }
        .shown();
        let shown = Shown::new(placement, taskbar(media, BackButton::Hidden)?)?;
        let mut centred = vec![
            (Part::IdentityDisc, Part::Identity),
            (Part::PlayPill, Part::PlayPause),
            (Part::PlayPauseGlyph, Part::PlayPill),
        ];
        if placement.0 == TaskbarEdge::Bottom {
            centred.push((Part::PreviousGlyph, Part::Previous));
            centred.push((Part::NextGlyph, Part::Next));
        }
        for (content, part) in centred {
            assert_eq!(
                shown.bounds(content)?.center(),
                shown.bounds(part)?.center(),
                "{placement:?} {content:?} {cover:?} {app_icon:?}"
            );
        }
    }
    Ok(())
}

#[test]
fn content_lies_the_gap_away_from_the_island_and_the_margin_inside_the_open_edges() -> TestResult {
    let (gap, margin) = (Dp::new(12.0), Dp::new(20.0));
    for placement in PLACEMENTS {
        let shown = Shown::new(placement, taskbar(None, BackButton::Hidden)?)?;
        let island = shown.bounds(Part::Island)?;
        let edge = settings(placement).screen_edge();
        let inset = edge.content_insets(TaskbarDock::Floating, gap, margin);
        let (start, breadth, beside, open) = match edge {
            ScreenEdge::Bottom => (
                island.y,
                island.height,
                inset.bottom,
                [inset.left, inset.top, inset.right],
            ),
            ScreenEdge::Left => (
                island.x,
                island.width,
                inset.left,
                [inset.top, inset.right, inset.bottom],
            ),
            ScreenEdge::Right => (
                island.x,
                island.width,
                inset.right,
                [inset.left, inset.top, inset.bottom],
            ),
        };

        assert_eq!(beside - (start + breadth), gap, "{placement:?}");
        assert_eq!(open, [margin; 3], "{placement:?}");
    }
    Ok(())
}

#[test]
fn transport_buttons_draw_outlined_icons() -> TestResult {
    let placement = (TaskbarEdge::Bottom, Side::Left);
    let states: [(PlaybackState, [&Icon; 3]); 2] = [
        (
            PlaybackState::Paused,
            [
                lucide::PLAY.icon()?,
                lucide::SKIP_BACK.icon()?,
                lucide::SKIP_FORWARD.icon()?,
            ],
        ),
        (
            PlaybackState::Playing,
            [
                lucide::PAUSE.icon()?,
                lucide::SKIP_BACK.icon()?,
                lucide::SKIP_FORWARD.icon()?,
            ],
        ),
    ];
    for (playback, icons) in states {
        let media = loaded(Some(playback), &EVERY_KEY, None);
        let shown = Shown::new(placement, taskbar(media, BackButton::Hidden)?)?;
        let drawn: Vec<(Point, Vec<Segment>, Option<Dp>)> = shown
            .screen
            .commands()
            .into_iter()
            .filter_map(|command| match command {
                DrawCommand::Path {
                    start,
                    segments,
                    stroke,
                    ..
                } => Some((start, segments.to_vec(), stroke)),
                _ => None,
            })
            .collect();
        for icon in icons {
            for path in icon.paths {
                let matching: Vec<_> = drawn
                    .iter()
                    .filter(|(start, segments, _)| {
                        *start == path.start && segments.as_slice() == path.segments
                    })
                    .collect();
                assert!(!matching.is_empty(), "{playback:?} missing transport path");
                assert!(
                    matching.iter().all(|(_, _, stroke)| stroke.is_some()),
                    "{playback:?} transport path should be outlined"
                );
            }
        }
    }
    Ok(())
}
