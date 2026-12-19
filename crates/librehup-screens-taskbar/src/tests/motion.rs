// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use lavashell_core::prelude::{ColorScheme, Density, Point, Rect, State, View, Viewport};
use librehup_screens_controls::Taps;
use librehup_screens_controls::motion::GEOMETRY;
use librehup_screens_test_support::motion::assert_glides;
use librehup_screens_test_support::{Screen, Wallpaper};
use librehup_screens_theme::VehicleTheme;
use librehup_settings_core::{Side, TaskbarEdge};

use super::{
    EVERY_KEY, MOTION_SETTLES_WITHIN, PLACEMENTS, Shown, TestApp, TestError, TestResult, VEHICLE,
    playing, settings, taskbar,
};
use crate::part::Part;
use crate::{
    BackButton, HomeSlot, IslandGlass, ScreenEdge, SlotPresence, Taskbar, TaskbarFrame,
    TaskbarMenu, TaskbarMode, TaskbarState,
};

struct Moving {
    screen: Screen,
    state: State<TaskbarState<TestApp>>,
    theme: VehicleTheme,
}

impl Moving {
    fn new(
        placement: (TaskbarEdge, Side),
        state: TaskbarState<TestApp>,
    ) -> Result<Self, TestError> {
        let state = State::new(state);
        let shown_state = state.clone();
        let theme = VehicleTheme::vehicle(&Wallpaper::default().palettes(), ColorScheme::Light);
        let shown_theme = theme.clone();
        let taps = Taps::new(|_| {});
        let taskbar = Taskbar::new()?;
        let menu = TaskbarMenu::default();
        let view = View::new(lavashell_test_fixtures::facts(), move |ui| {
            shown_state.with(|state| {
                taskbar.compose(
                    ui,
                    TaskbarFrame {
                        theme: &shown_theme,
                        state,
                        menu: &menu,
                        taps: &taps,
                    },
                    settings(placement),
                    IslandGlass::Own,
                );
            });
        });
        let screen = Screen::new(view, Viewport::new(VEHICLE, Density::ONE));
        Ok(Self {
            screen,
            state,
            theme,
        })
    }

    fn at_rest(
        placement: (TaskbarEdge, Side),
        state: TaskbarState<TestApp>,
    ) -> Result<Self, TestError> {
        let mut moving = Self::new(placement, state)?;
        moving.screen.advance(MOTION_SETTLES_WITHIN)?;
        Ok(moving)
    }

    fn follow(&mut self, part: Part) -> Result<Vec<Rect>, TestError> {
        Ok(self.screen.follow(&part.tag(), MOTION_SETTLES_WITHIN)?)
    }

    fn composes(&self, part: Part) -> bool {
        self.screen.view().bounds_of(&part.tag()).is_some()
    }

    fn painted_back(&self, at: Point) -> Option<Rect> {
        let back = self.theme.colors.primary;
        (self.screen.fills_at(at).into_iter())
            .find(|fill| fill.has_the_hue_of(back))
            .map(|fill| fill.outline.rect)
    }
}

fn past_the_edge(edge: ScreenEdge, place: Rect, resting: Rect) -> bool {
    match edge {
        ScreenEdge::Bottom => place.y > resting.y && place.x == resting.x,
        ScreenEdge::Left => place.x < resting.x && place.y == resting.y,
        ScreenEdge::Right => place.x > resting.x && place.y == resting.y,
    }
}

#[test]
fn the_taskbar_slides_in_from_its_edge_and_comes_to_rest_where_it_is_laid_out() -> TestResult {
    for placement in PLACEMENTS {
        let edge = ScreenEdge::of(placement.0, placement.1);
        let resting = Shown::new(placement, taskbar(None, BackButton::Hidden)?)?;
        let resting = resting.bounds(Part::Island)?;
        let mut entering = Moving::new(placement, taskbar(None, BackButton::Hidden)?)?;

        let path = entering.follow(Part::Island)?;

        let start = path[0];
        assert!(
            past_the_edge(edge, start, resting),
            "{placement:?}: {start:?}"
        );
        assert_glides(&path, start, resting, &format!("{placement:?}"));
    }
    Ok(())
}

#[test]
fn media_that_starts_playing_rises_in_from_the_edge_and_rests_where_a_taskbar_with_media_has_it()
-> TestResult {
    for placement in PLACEMENTS {
        let edge = ScreenEdge::of(placement.0, placement.1);
        let with_media = || taskbar(playing(&EVERY_KEY), BackButton::Hidden);
        let laid_out = Shown::new(placement, with_media()?)?.bounds(Part::MediaWell)?;
        let mut moving = Moving::at_rest(placement, taskbar(None, BackButton::Hidden)?)?;
        let launcher = moving.screen.bounds(&Part::LauncherDisc.tag())?;

        moving.state.set(with_media()?);
        let path = moving.follow(Part::MediaWell)?;

        let start = path[0];
        assert!(
            past_the_edge(edge, start, laid_out),
            "{placement:?}: {start:?}"
        );
        assert_glides(&path, start, laid_out, &format!("{placement:?}"));
        let still = moving.screen.bounds(&Part::LauncherDisc.tag())?;
        assert_eq!(still, launcher, "{placement:?}");
    }
    Ok(())
}

#[test]
fn back_that_hides_while_it_grows_in_shrinks_away_from_where_it_was_and_leaves() -> TestResult {
    for placement in PLACEMENTS {
        let mut growing = Moving::at_rest(placement, taskbar(None, BackButton::Hidden)?)?;
        growing.state.set(taskbar(None, BackButton::Shown)?);
        let grow = growing.follow(Part::BackDisc)?;
        let widths: Vec<f64> = grow.iter().map(|disc| disc.width.get()).collect();
        let fastest =
            (widths.windows(2)).fold(0.0, |fastest, pair| (pair[1] - pair[0]).max(fastest));
        assert!(fastest > 0.0, "{placement:?}: back does not grow in");

        let mut moving = Moving::at_rest(placement, taskbar(None, BackButton::Hidden)?)?;
        moving.state.set(taskbar(None, BackButton::Shown)?);
        let midway = moving.screen.after_frames(&Part::BackDisc.tag(), 3)?;
        assert!(
            midway.width < grow[grow.len() - 1].width,
            "{placement:?}: {midway:?}"
        );
        moving.state.set(taskbar(None, BackButton::Hidden)?);
        moving.screen.frame()?;
        let Some(leaving) = moving.painted_back(midway.center()) else {
            panic!("{placement:?}: back vanished at once");
        };

        let changed_by = (leaving.width - midway.width).get().abs();
        assert!(
            changed_by <= fastest,
            "{placement:?}: {midway:?} to {leaving:?}"
        );
        moving.screen.advance(MOTION_SETTLES_WITHIN)?;
        assert_eq!(moving.painted_back(midway.center()), None, "{placement:?}");
        assert!(
            moving
                .screen
                .view()
                .bounds_of(&Part::BackDisc.tag())
                .is_none()
        );
    }
    Ok(())
}

fn away(app: TestApp) -> HomeSlot<TestApp> {
    HomeSlot {
        app,
        name: app.to_owned(),
        icon: None,
        badge: None,
        presence: SlotPresence::Away,
    }
}

fn slotted(home_slots: Vec<HomeSlot<TestApp>>) -> Result<TaskbarState<TestApp>, TestError> {
    let mut state = taskbar(None, BackButton::Hidden)?;
    if let TaskbarMode::Interactive {
        home_slots: slots, ..
    } = &mut state.mode
    {
        *slots = home_slots;
    }
    Ok(state)
}

#[test]
fn slots_left_after_one_leaves_glide_into_its_room_and_rest_where_fewer_slots_lie() -> TestResult {
    let mut glided = 0;
    for placement in PLACEMENTS {
        let three = || slotted(vec![away("Maps"), away("Gallery"), away("Transit")]);
        let two = || slotted(vec![away("Gallery"), away("Transit")]);
        let laid_out = Shown::new(placement, two()?)?;
        let mut moving = Moving::at_rest(placement, three()?)?;
        let before = moving.screen.bounds(&Part::HomeSlot { place: 1 }.tag())?;

        moving.state.set(two()?);
        let path = moving.follow(Part::HomeSlot { place: 0 })?;

        let after = laid_out.bounds(Part::HomeSlot { place: 0 })?;
        if before == after {
            assert!(
                path.iter().all(|&place| place == after),
                "{placement:?}: {path:?}"
            );
        } else {
            assert_glides(&path, before, after, &format!("{placement:?}"));
            glided += 1;
        }
        let last = laid_out.bounds(Part::HomeSlot { place: 1 })?;
        assert_eq!(
            moving.screen.bounds(&Part::HomeSlot { place: 1 }.tag())?,
            last
        );
        assert!(
            !moving.composes(Part::HomeSlot { place: 2 }),
            "{placement:?}"
        );
    }
    assert!(glided > 0, "no slot moves in any placement");
    Ok(())
}

#[test]
fn handing_off_and_returning_shared_glass_never_replays_edge_entrance() -> TestResult {
    let placement = (TaskbarEdge::Bottom, Side::Left);
    let state = State::new(taskbar(None, BackButton::Shown)?);
    let glass = State::new(IslandGlass::Shared);
    let (shown_state, shown_glass) = (state.clone(), glass.clone());
    let theme = VehicleTheme::vehicle(&Wallpaper::default().palettes(), ColorScheme::Light);
    let taps = Taps::new(|_| {});
    let bar = Taskbar::new()?;
    let menu = TaskbarMenu::default();
    let view = View::new(lavashell_test_fixtures::facts(), move |ui| {
        shown_state.with(|state| {
            bar.compose(
                ui,
                TaskbarFrame {
                    theme: &theme,
                    state,
                    menu: &menu,
                    taps: &taps,
                },
                settings(placement),
                shown_glass.get(),
            );
        });
    });
    let mut screen = Screen::new(view, Viewport::new(VEHICLE, Density::ONE));
    screen.advance(MOTION_SETTLES_WITHIN)?;
    let resting = screen.bounds(&Part::Island.tag())?;

    glass.set(IslandGlass::HandedOff);
    screen.frame()?;
    assert!(screen.view().bounds_of(&Part::Island.tag()).is_none());
    assert!(screen.view().bounds_of(&Part::Launcher.tag()).is_none());
    assert!(screen.view().bounds_of(&Part::Back.tag()).is_none());

    glass.set(IslandGlass::Returning {
        motion: GEOMETRY,
        content_after: Duration::from_millis(100),
    });
    let path = screen.follow(&Part::Island.tag(), MOTION_SETTLES_WITHIN)?;
    assert!(
        path.iter()
            .all(|place| !past_the_edge(ScreenEdge::Bottom, *place, resting)),
        "returning glass must not slide in from beyond the bottom edge: {path:?}"
    );
    assert_eq!(screen.bounds(&Part::Island.tag())?, resting);

    glass.set(IslandGlass::Shared);
    screen.frame()?;
    assert_eq!(screen.bounds(&Part::Island.tag())?, resting);
    assert!(screen.view().bounds_of(&Part::Launcher.tag()).is_some());
    assert!(screen.view().bounds_of(&Part::Back.tag()).is_some());
    Ok(())
}
