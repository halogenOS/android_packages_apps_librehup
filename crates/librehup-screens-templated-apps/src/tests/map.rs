// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::{
    Density, Dp, Insets, MOTION, MotionPreference, Point, Rect, State, View, Viewport,
};
use lavashell_core::ui::TouchId;
use lavashell_core::view::InputEvent;
use librehup_screens_controls::Taps;
use librehup_screens_test_support::{Screen, encloses};
use librehup_settings_core::HourCycle;
use librehup_templated_apps::{
    Loadable, MapGesture, NavigationInfo, NavigationMessage, Template, TemplatedApp,
    TemplatedAppInteraction, Toast, ToastLength, VisibleArea,
};
use num_traits::ToPrimitive;

use super::fixtures::{ARRIVAL, action_id, app_showing, navigation};
use super::{Shown, TestError, TestResult, VEHICLE, bottom, dark_theme, right, screens};
use crate::metrics::TURN_PANEL_WIDTH;
use crate::{Part, ShellCover, ShownTemplatedApp, TemplateImages};

fn guiding() -> Result<Shown, TestError> {
    Shown::of(Template::Navigation(navigation()))
}

fn without_visible_areas(sent: Vec<TemplatedAppInteraction>) -> Vec<TemplatedAppInteraction> {
    (sent.into_iter())
        .filter(|interaction| {
            !matches!(interaction, TemplatedAppInteraction::VisibleAreaChanged(_))
        })
        .collect()
}

#[test]
fn the_turn_panel_shows_the_turn_its_lanes_the_turn_after_it_and_the_arrival() -> TestResult {
    let shown = guiding()?;
    let panel = shown.bounds(&Part::TurnPanel)?;
    for part in [Part::Maneuver, Part::Lanes, Part::NextStep, Part::Arrival] {
        let bounds = shown.bounds(&part)?;
        assert!(encloses(panel, bounds), "{part:?}: {bounds:?} {panel:?}");
    }
    for text in [
        "350 m",
        "Calle San Martín",
        "Then",
        "Avenida del Libertador",
        ARRIVAL,
    ] {
        assert!(shown.shows_text(text), "{text}: {:?}", shown.texts());
    }
    let (maneuver, next) = (
        shown.bounds(&Part::Maneuver)?,
        shown.bounds(&Part::NextStep)?,
    );
    assert!(maneuver.y < next.y);
    Ok(())
}

#[test]
fn a_message_of_the_app_takes_the_place_of_the_turn() -> TestResult {
    let mut shown = guiding()?;
    shown.change_app(|app| {
        if let Some(Template::Navigation(navigation)) =
            app.screen.as_mut().map(|screen| &mut screen.template)
        {
            navigation.info = Some(NavigationInfo::Message(NavigationMessage {
                title: "Rerouting".to_owned(),
                text: None,
                image: None,
            }));
        }
    })?;
    assert!(shown.shows_text("Rerouting") && !shown.shows(&Part::Maneuver));
    assert!(shown.shows(&Part::Arrival));
    shown.change_app(|app| {
        if let Some(Template::Navigation(navigation)) =
            app.screen.as_mut().map(|screen| &mut screen.template)
        {
            navigation.info = Some(NavigationInfo::Routing(Loadable::Loading));
        }
    })?;
    assert!(shown.shows(&Part::Loading));
    Ok(())
}

#[test]
fn the_app_learns_the_area_between_the_panel_and_the_buttons_once() -> TestResult {
    let mut shown = guiding()?;
    let area = shown.bounds(&Part::VisibleArea)?;
    let (panel, buttons) = (
        shown.bounds(&Part::TurnPanel)?,
        shown.bounds(&Part::ActionStrip)?,
    );
    assert!(
        right(panel) <= area.x && right(area) <= buttons.x,
        "{panel:?} {area:?} {buttons:?}"
    );
    assert!(area.width > VEHICLE.width / 2.0, "{area:?}");
    assert_eq!(shown.take_sent(), Vec::from_iter(learns(area)));
    shown.frame()?;
    assert_eq!(shown.take_sent(), []);
    Ok(())
}

fn learns(area: Rect) -> Option<TemplatedAppInteraction> {
    let whole = |dp: Dp| dp.get().round().to_i32();
    Some(TemplatedAppInteraction::VisibleAreaChanged(VisibleArea {
        left: whole(area.x)?,
        top: whole(area.y)?,
        right: whole(right(area))?,
        bottom: whole(bottom(area))?,
    }))
}

#[test]
fn a_tap_on_the_map_clicks_it_where_the_finger_was() -> TestResult {
    let mut shown = guiding()?;
    let at = shown.bounds(&Part::VisibleArea)?.center();
    let sent = shown.take_sent();
    assert_eq!(sent.len(), 1);
    shown.screen.tap_at(at);
    shown.frame()?;
    assert_eq!(
        shown.take_sent(),
        [TemplatedAppInteraction::MapGesture(MapGesture::Click {
            x: at.x.get(),
            y: at.y.get(),
        })]
    );
    Ok(())
}

#[test]
fn a_swipe_on_the_map_scrolls_it_and_flings_it_on() -> TestResult {
    let mut shown = guiding()?;
    let from = shown.bounds(&Part::VisibleArea)?.center();
    let to = Point::new(from.x + Dp::new(100.0), from.y);
    let sent = shown.take_sent();
    assert_eq!(sent.len(), 1);
    shown.screen.swipe(from, to)?;
    shown.frame()?;
    let sent = shown.take_sent();
    let [
        TemplatedAppInteraction::MapGesture(MapGesture::Scroll { dx, dy }),
        TemplatedAppInteraction::MapGesture(MapGesture::Fling { vx, vy }),
    ] = sent.as_slice()
    else {
        panic!("a swipe sent {sent:?}");
    };
    assert!((*dx + 100.0).abs() < 1e-9 && dy.abs() < 1e-9, "{dx} {dy}");
    assert!(*vx > 0.0 && vy.abs() < 1e-9, "{vx} {vy}");
    Ok(())
}

#[test]
fn a_pinch_on_the_map_scales_it_without_scrolling_or_clicking() -> TestResult {
    let mut shown = guiding()?;
    let middle = shown.bounds(&Part::VisibleArea)?.center();
    let sent = shown.take_sent();
    assert_eq!(sent.len(), 1);
    let reach = Dp::new(40.0);
    let finger = |point, x| {
        let at = Point::new(x, middle.y);
        lavashell_test_fixtures::finger_at_millis(TouchId { seat: 0, point }, at, 0)
    };
    let (first, second, apart) = (middle.x - reach, middle.x + reach, middle.x + reach * 3.0);
    shown.screen.input(InputEvent::TouchDown(finger(1, first)));
    shown.screen.input(InputEvent::TouchDown(finger(2, second)));
    shown.screen.input(InputEvent::TouchMove(finger(2, apart)));
    shown.screen.input(InputEvent::TouchUp(finger(2, apart)));
    shown.screen.input(InputEvent::TouchUp(finger(1, first)));
    shown.frame()?;
    let sent = shown.take_sent();
    let factors: Vec<f64> = (sent.iter())
        .filter_map(|interaction| match interaction {
            TemplatedAppInteraction::MapGesture(MapGesture::Scale { factor, .. }) => Some(*factor),
            _ => None,
        })
        .collect();
    assert_eq!(factors.len(), sent.len(), "{sent:?}");
    let total: f64 = factors.iter().product();
    assert!((total - 2.0).abs() < 1e-9, "{sent:?}");
    Ok(())
}

#[test]
fn panning_leaves_only_the_map_buttons_with_the_one_to_stop() -> TestResult {
    let mut shown = guiding()?;
    assert!(!shown.shows(&Part::PanSwitch));
    shown.tap(&Part::Action(action_id(41)))?;
    assert!(shown.shows(&Part::PanSwitch) && shown.shows(&Part::MapActionStrip));
    assert!(!shown.shows(&Part::TurnPanel) && !shown.shows(&Part::ActionStrip));
    shown.tap(&Part::PanSwitch)?;
    assert!(shown.shows(&Part::TurnPanel) && !shown.shows(&Part::PanSwitch));
    assert_eq!(
        without_visible_areas(shown.take_sent()),
        [
            TemplatedAppInteraction::PanModeChanged(true),
            TemplatedAppInteraction::PanModeChanged(false),
        ]
    );
    Ok(())
}

#[test]
fn while_panning_the_app_learns_the_wider_area() -> TestResult {
    let mut shown = guiding()?;
    let narrow = shown.bounds(&Part::VisibleArea)?;
    shown.tap(&Part::Action(action_id(41)))?;
    let wide = shown.bounds(&Part::VisibleArea)?;
    assert!(
        wide.x < narrow.x && wide.width > narrow.width,
        "{narrow:?} {wide:?}"
    );
    assert_eq!(shown.take_sent().last().cloned(), learns(wide));
    Ok(())
}

#[test]
fn the_pan_action_ends_panning_while_the_user_moves_the_map() -> TestResult {
    let mut shown = guiding()?;
    shown.tap(&Part::Action(action_id(41)))?;
    assert!(shown.shows(&Part::PanSwitch));
    shown.tap(&Part::Action(action_id(41)))?;
    assert!(!shown.shows(&Part::PanSwitch) && shown.shows(&Part::TurnPanel));
    assert_eq!(
        without_visible_areas(shown.take_sent()),
        [
            TemplatedAppInteraction::PanModeChanged(true),
            TemplatedAppInteraction::PanModeChanged(false),
        ]
    );
    Ok(())
}

#[test]
fn an_app_that_does_not_follow_pan_mode_learns_nothing_of_it() -> TestResult {
    let mut template = navigation();
    template.map.follows_pan_mode = false;
    let mut shown = Shown::of(Template::Navigation(template))?;
    shown.tap(&Part::Action(action_id(41)))?;
    assert!(shown.shows(&Part::PanSwitch));
    shown.tap(&Part::PanSwitch)?;
    assert!(!shown.shows(&Part::PanSwitch));
    assert_eq!(without_visible_areas(shown.take_sent()), []);
    Ok(())
}

#[test]
fn panning_outlives_a_refresh_of_the_screen_and_tells_the_app_of_no_new_area() -> TestResult {
    let mut shown = guiding()?;
    shown.tap(&Part::Action(action_id(41)))?;
    assert!(shown.shows(&Part::PanSwitch));
    assert_eq!(
        without_visible_areas(shown.take_sent()),
        [TemplatedAppInteraction::PanModeChanged(true)]
    );
    shown.refresh_in_place()?;
    shown.frame()?;
    assert!(shown.shows(&Part::PanSwitch) && !shown.shows(&Part::TurnPanel));
    assert_eq!(shown.take_sent(), []);
    Ok(())
}

#[test]
fn a_drag_goes_on_over_a_refresh_of_the_screen() -> TestResult {
    let mut shown = guiding()?;
    let from = shown.bounds(&Part::VisibleArea)?.center();
    assert_eq!(shown.take_sent().len(), 1);
    let finger = |x| {
        let at = Point::new(x, from.y);
        lavashell_test_fixtures::finger_at_millis(TouchId { seat: 0, point: 1 }, at, 0)
    };
    let (middle, end) = (from.x - Dp::new(40.0), from.x - Dp::new(80.0));
    shown.screen.input(InputEvent::TouchDown(finger(from.x)));
    shown.screen.input(InputEvent::TouchMove(finger(middle)));
    shown.refresh_in_place()?;
    shown.screen.input(InputEvent::TouchMove(finger(end)));
    shown.screen.input(InputEvent::TouchUp(finger(end)));
    shown.frame()?;
    let scrolled: f64 = (shown.take_sent().iter())
        .filter_map(|sent| match sent {
            TemplatedAppInteraction::MapGesture(MapGesture::Scroll { dx, .. }) => Some(*dx),
            _ => None,
        })
        .sum();
    assert!((scrolled - 80.0).abs() < 1e-9, "{scrolled}");
    Ok(())
}

const TASKBAR: Dp = Dp::new(80.0);
const KEYBOARD: Dp = Dp::new(200.0);

fn guiding_under_taskbar_and_keyboard() -> Result<Shown, TestError> {
    let cover = ShellCover {
        edges: Insets {
            left: TASKBAR,
            ..Insets::default()
        },
        keyboard_height: KEYBOARD.into(),
    };
    let app = app_showing(Template::Navigation(navigation()));
    Shown::covered(app, cover)
}

#[test]
fn the_map_runs_under_the_taskbar_and_the_keyboard_while_every_control_stays_clear() -> TestResult {
    let mut shown = guiding_under_taskbar_and_keyboard()?;
    assert_eq!(shown.bounds(&Part::MapSurface)?, Rect::from_size(VEHICLE));
    let toast = Toast {
        text: "Route saved".to_owned(),
        length: ToastLength::Short,
    };
    shown.change_app(|app| app.toast = Some(toast))?;
    let uncovered = Rect::new(
        TASKBAR,
        Dp::ZERO,
        VEHICLE.width - TASKBAR,
        VEHICLE.height - KEYBOARD,
    );
    for part in [
        Part::TurnPanel,
        Part::ActionStrip,
        Part::MapActionStrip,
        Part::VisibleArea,
        Part::Toast,
    ] {
        let bounds = shown.bounds(&part)?;
        assert!(encloses(uncovered, bounds), "{part:?}: {bounds:?}");
    }
    Ok(())
}

#[test]
fn the_app_learns_its_area_and_clicks_in_pixels_of_its_whole_map() -> TestResult {
    let mut shown = guiding_under_taskbar_and_keyboard()?;
    let area = shown.bounds(&Part::VisibleArea)?;
    assert_eq!(shown.take_sent(), Vec::from_iter(learns(area)));
    let at = area.center();
    shown.screen.tap_at(at);
    shown.frame()?;
    assert_eq!(
        shown.take_sent(),
        [TemplatedAppInteraction::MapGesture(MapGesture::Click {
            x: at.x.get(),
            y: at.y.get(),
        })]
    );
    Ok(())
}

#[test]
fn a_bottom_taskbar_and_keyboard_clear_only_the_taller_of_the_two() -> TestResult {
    let cover = ShellCover {
        edges: Insets {
            bottom: TASKBAR,
            ..Insets::default()
        },
        keyboard_height: KEYBOARD.into(),
    };
    let mut shown = Shown::covered(app_showing(Template::Navigation(navigation())), cover)?;
    shown.change_app(|app| {
        app.toast = Some(Toast {
            text: "Route saved".to_owned(),
            length: ToastLength::Short,
        });
    })?;
    let toast = shown.bounds(&Part::Toast)?;
    let expected_bottom = VEHICLE.height - KEYBOARD - Dp::new(12.0);
    assert_eq!(toast.y + toast.height, expected_bottom);
    Ok(())
}

#[test]
fn turn_panel_visible_area_starts_immediately_after_turn_panel_width() -> TestResult {
    let shown = guiding()?;
    let spacing = dark_theme().spacing;
    let panel = shown.bounds(&Part::TurnPanel)?;
    let area = shown.bounds(&Part::VisibleArea)?;
    assert_eq!(panel.width, TURN_PANEL_WIDTH);
    assert_eq!(area.x, panel.x + TURN_PANEL_WIDTH + spacing.gap);
    Ok(())
}

#[test]
fn map_action_strip_aligns_buttons_of_different_widths_to_their_right_edge() -> TestResult {
    let shown = guiding()?;
    let pan = shown.bounds(&Part::Action(action_id(41)))?;
    let zoom = shown.bounds(&Part::Action(action_id(42)))?;
    assert!(
        zoom.width > pan.width,
        "expected titled button {zoom:?} wider than icon button {pan:?}"
    );
    assert_eq!(right(pan), right(zoom));
    Ok(())
}

#[test]
fn long_next_step_road_name_stays_inside_turn_panel() -> TestResult {
    let mut nav = navigation();
    if let Some(NavigationInfo::Routing(Loadable::Loaded(routing))) = nav.info.as_mut()
        && let Some(next) = routing.next_step.as_mut()
    {
        next.road = Some(
            "Avenida del Libertador General Jose de San Martin Expressway Northbound".to_owned(),
        );
    }
    let shown = Shown::of(Template::Navigation(nav))?;
    let panel = shown.bounds(&Part::TurnPanel)?;
    let next_step = shown.bounds(&Part::NextStep)?;
    assert!(
        encloses(panel, next_step),
        "next step {next_step:?} overflows panel {panel:?}"
    );
    Ok(())
}

struct ShownMap {
    screen: Screen,
    cover: State<Insets>,
    sent: State<Vec<TemplatedAppInteraction>>,
}

impl ShownMap {
    fn new(app: TemplatedApp, cover: Insets) -> Result<Self, TestError> {
        let screens = screens()?;
        let cover = State::new(cover);
        let sent = State::new(Vec::new());
        let (shown_cover, recorded) = (cover.clone(), sent.clone());
        let taps = Taps::new(move |interaction| recorded.update(|sent| sent.push(interaction)));
        let theme = dark_theme();
        let images = TemplateImages::default();
        let view = View::new(lavashell_test_fixtures::facts(), move |ui| {
            let shown = ShownTemplatedApp {
                app: &app,
                images: &images,
                map_frame: None,
                hour_cycle: HourCycle::TwentyFourHour,
                taps: &taps,
            };
            screens.compose_map(ui, &theme, &shown, shown_cover.get());
        });
        view.provide(&MOTION, MotionPreference::Reduced);
        let mut screen = Screen::new(view, Viewport::new(VEHICLE, Density::ONE));
        screen.frame()?;
        Ok(Self {
            screen,
            cover,
            sent,
        })
    }

    fn set_cover(&mut self, cover: Insets) -> TestResult {
        self.cover.set(cover);
        Ok(self.screen.frame()?)
    }

    fn take_sent(&self) -> Vec<TemplatedAppInteraction> {
        self.sent.update(std::mem::take)
    }
}

#[test]
fn compose_map_reports_visible_area_for_cover_updates_on_cover_change_and_passes_gestures()
-> TestResult {
    let page = dark_theme().spacing.page;
    let initial = Insets {
        top: Dp::ZERO,
        right: Dp::new(340.0),
        bottom: Dp::new(112.0),
        left: Dp::ZERO,
    };
    let mut shown = ShownMap::new(app_showing(Template::Navigation(navigation())), initial)?;
    assert_eq!(
        shown.screen.bounds(&Part::MapSurface.tag())?,
        Rect::from_size(VEHICLE)
    );
    let initial_area = shown.screen.bounds(&Part::VisibleArea.tag())?;
    assert_eq!(
        initial_area,
        Rect::new(
            initial.left + page,
            initial.top + page,
            VEHICLE.width - initial.left - initial.right - page * 2.0,
            VEHICLE.height - initial.top - initial.bottom - page * 2.0,
        )
    );
    assert_eq!(shown.take_sent(), Vec::from_iter(learns(initial_area)));

    let tap_at = initial_area.center();
    shown.screen.tap_at(tap_at);
    shown.screen.frame()?;
    assert_eq!(
        shown.take_sent(),
        [TemplatedAppInteraction::MapGesture(MapGesture::Click {
            x: tap_at.x.get(),
            y: tap_at.y.get(),
        })]
    );

    let swipe_from = initial_area.center();
    let swipe_to = Point::new(swipe_from.x + Dp::new(80.0), swipe_from.y);
    shown.screen.swipe(swipe_from, swipe_to)?;
    shown.screen.frame()?;
    let swipe_sent = shown.take_sent();
    assert!(
        matches!(
            swipe_sent.as_slice(),
            [
                TemplatedAppInteraction::MapGesture(MapGesture::Scroll { .. }),
                TemplatedAppInteraction::MapGesture(MapGesture::Fling { .. }),
            ]
        ),
        "expected scroll and fling, got {swipe_sent:?}"
    );

    let taskbar_only = Insets {
        bottom: Dp::new(112.0),
        ..Insets::default()
    };
    shown.set_cover(taskbar_only)?;
    let wider_area = shown.screen.bounds(&Part::VisibleArea.tag())?;
    assert_eq!(
        wider_area,
        Rect::new(
            page,
            page,
            VEHICLE.width - page * 2.0,
            VEHICLE.height - taskbar_only.bottom - page * 2.0,
        )
    );
    assert_eq!(shown.take_sent(), Vec::from_iter(learns(wider_area)));

    let left_taskbar = Insets {
        left: Dp::new(80.0),
        ..Insets::default()
    };
    shown.set_cover(left_taskbar)?;
    let shifted_area = shown.screen.bounds(&Part::VisibleArea.tag())?;
    assert_eq!(
        shifted_area,
        Rect::new(
            left_taskbar.left + page,
            page,
            VEHICLE.width - left_taskbar.left - page * 2.0,
            VEHICLE.height - page * 2.0,
        )
    );
    assert_eq!(shown.take_sent(), Vec::from_iter(learns(shifted_area)));
    Ok(())
}
