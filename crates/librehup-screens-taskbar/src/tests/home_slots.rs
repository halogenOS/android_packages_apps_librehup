// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::{Brush, Color, Dp, DrawCommand, Image, Key, Rect};
use librehup_screens_controls::{AppBadge, AppFace, HELD_PRESS_SCALE, STATE_CHANGE};
use librehup_screens_test_support::{
    encloses, fill_index_around, icon_outlines, icon_path_indices, nearly_equal,
    stroke_index_around,
};
use librehup_settings_core::{Side, TaskbarEdge};

use super::{
    MOTION_SETTLES_WITHIN, PLACEMENTS, Shown, TestApp, TestError, TestResult, VEHICLE, image,
    taskbar,
};
use crate::part::Part;
use crate::slots::slots_shown;
use crate::{BackButton, HomeSlot, SlotPresence, TaskbarAction, TaskbarMode};

fn slot(app: TestApp, presence: SlotPresence, icon: Option<Image>) -> HomeSlot<TestApp> {
    HomeSlot {
        app,
        name: app.to_owned(),
        icon: icon.map(AppFace::Picture),
        badge: None,
        presence,
    }
}

fn with_slots(
    placement: (TaskbarEdge, Side),
    home_slots: Vec<HomeSlot<TestApp>>,
) -> Result<Shown, TestError> {
    let mut state = taskbar(None, BackButton::Hidden)?;
    if let TaskbarMode::Interactive {
        home_slots: slots, ..
    } = &mut state.mode
    {
        *slots = home_slots;
    }
    Shown::new(placement, state)
}

fn three_slots() -> Vec<HomeSlot<TestApp>> {
    vec![
        slot("Maps", SlotPresence::Focused, Some(image())),
        slot("Gallery", SlotPresence::Away, None),
        slot("Transit", SlotPresence::Away, None),
    ]
}

fn ring_strokes(shown: &Shown, place: usize) -> Result<Vec<Color>, TestError> {
    let ring = shown.bounds(Part::HomeSlotRing { place })?;
    let strokes = (shown.screen.commands().into_iter())
        .filter_map(|command| match command {
            DrawCommand::Stroke { shape, stroke } if shape.bounds() == ring => Some(stroke.brush),
            _ => None,
        })
        .filter_map(|brush| match brush {
            Brush::Solid(color) => Some(color),
            Brush::Gradient(_) => None,
        })
        .collect();
    Ok(strokes)
}

fn is_selected(shown: &Shown, place: usize) -> Result<Option<bool>, TestError> {
    let bounds = shown.bounds(Part::HomeSlot { place })?;
    let nodes = shown.screen.view().accessibility().nodes.values();
    Ok((nodes.filter(|node| node.bounds == bounds)).find_map(|node| node.state.selected))
}

fn name_of(shown: &Shown, place: usize) -> Result<Option<String>, TestError> {
    let bounds = shown.bounds(Part::HomeSlot { place })?;
    let nodes = shown.screen.view().accessibility().nodes.values();
    Ok((nodes.filter(|node| node.bounds == bounds)).find_map(|node| node.name.clone()))
}

#[test]
fn a_tap_on_a_home_slot_sends_its_app_on_every_edge() -> TestResult {
    for placement in PLACEMENTS {
        let mut shown = with_slots(placement, three_slots())?;
        for (place, app) in ["Maps", "Gallery", "Transit"].into_iter().enumerate() {
            assert_eq!(
                shown.tap(Part::HomeSlot { place })?,
                [TaskbarAction::ShowHomeApp(app)],
                "{app} {placement:?}"
            );
            assert_eq!(name_of(&shown, place)?.as_deref(), Some(app));
        }
    }
    Ok(())
}

#[test]
fn the_slot_of_the_app_home_shows_in_front_is_selected_and_ringed_in_the_primary() -> TestResult {
    let slots = vec![
        slot("Maps", SlotPresence::Focused, None),
        slot("Gallery", SlotPresence::Covered, None),
        slot("Transit", SlotPresence::Away, None),
    ];
    let shown = with_slots((TaskbarEdge::Bottom, Side::Left), slots)?;
    let colors = shown.theme.colors;

    assert_eq!(is_selected(&shown, 0)?, Some(true));
    assert_eq!(ring_strokes(&shown, 0)?, [colors.primary]);
    assert_eq!(is_selected(&shown, 1)?, Some(false));
    assert_eq!(ring_strokes(&shown, 1)?, [colors.on_surface_variant]);
    assert_eq!(is_selected(&shown, 2)?, Some(false));
    assert_eq!(ring_strokes(&shown, 2)?, []);
    Ok(())
}

#[test]
fn a_home_slot_draws_the_icon_of_its_app() -> TestResult {
    let icon = image();
    let slots = vec![slot("Maps", SlotPresence::Away, Some(icon.clone()))];
    let shown = with_slots((TaskbarEdge::Bottom, Side::Left), slots)?;
    let disc = shown.bounds(Part::HomeSlotRing { place: 0 })?;
    let drawn = (shown.screen.images().into_iter()).any(|(image, destination)| {
        image.id() == icon.id() && librehup_screens_test_support::encloses(disc, destination)
    });
    assert!(drawn);
    Ok(())
}

#[test]
fn a_home_slot_of_an_app_of_the_vehicle_screen_draws_its_glyph_inside_the_disc() -> TestResult {
    let glyph = lavashell_lucide::GAUGE.icon()?;
    let slots = vec![HomeSlot {
        app: "Vitals",
        name: "Vitals".to_owned(),
        icon: Some(AppFace::Glyph(glyph)),
        badge: None,
        presence: SlotPresence::Away,
    }];
    let shown = with_slots((TaskbarEdge::Bottom, Side::Left), slots)?;
    let disc = shown.bounds(Part::HomeSlotRing { place: 0 })?;
    assert!(
        shown.screen.path_bounds_inside(disc).is_some(),
        "no glyph drawn inside the disc {disc:?}"
    );
    Ok(())
}

#[test]
fn no_home_apps_compose_no_slots() -> TestResult {
    for placement in PLACEMENTS {
        let shown = with_slots(placement, Vec::new())?;
        assert!(!shown.composes(Part::HomeSlots), "{placement:?}");
    }
    Ok(())
}

#[test]
fn the_slots_follow_the_launcher_button_away_from_the_driver_along_a_bar() -> TestResult {
    for side in [Side::Left, Side::Right] {
        let shown = with_slots((TaskbarEdge::Bottom, side), three_slots())?;
        let start = |part| shown.bounds(part).map(|bounds| bounds.x);
        let from_driver = [
            Part::Launcher,
            Part::HomeSlot { place: 0 },
            Part::HomeSlot { place: 1 },
            Part::HomeSlot { place: 2 },
            Part::Status,
        ]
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
fn the_slots_rise_from_the_launcher_button_along_a_rail() -> TestResult {
    for side in [Side::Left, Side::Right] {
        let shown = with_slots((TaskbarEdge::Side, side), three_slots())?;
        let top = |part| shown.bounds(part).map(|bounds| bounds.y);
        assert!(top(Part::Status)? < top(Part::HomeSlot { place: 2 })?);
        assert!(top(Part::HomeSlot { place: 2 })? < top(Part::HomeSlot { place: 1 })?);
        assert!(top(Part::HomeSlot { place: 1 })? < top(Part::HomeSlot { place: 0 })?);
        assert!(top(Part::HomeSlot { place: 0 })? < top(Part::Launcher)?);
    }
    Ok(())
}

#[test]
fn at_most_four_slots_show_in_their_order() {
    let slots: Vec<_> = ["A", "B", "C", "D", "E"]
        .map(|app| slot(app, SlotPresence::Away, None))
        .into();
    let shown: Vec<TestApp> = slots_shown(&slots, 4).iter().map(|slot| slot.app).collect();
    assert_eq!(shown, ["A", "B", "C", "D"]);
}

#[test]
fn the_app_home_holds_takes_the_last_slot_when_it_does_not_fit() {
    for presence in [SlotPresence::Focused, SlotPresence::Covered] {
        let mut slots: Vec<_> = ["A", "B", "C", "D", "E"]
            .map(|app| slot(app, SlotPresence::Away, None))
            .into();
        slots.push(slot("Held", presence, None));
        let shown: Vec<TestApp> = slots_shown(&slots, 4).iter().map(|slot| slot.app).collect();
        assert_eq!(shown, ["A", "B", "C", "Held"], "{presence:?}");
    }
}

#[test]
fn a_long_press_on_a_home_slot_opens_its_menu_and_removes_the_app_on_choice() -> TestResult {
    let screen = Rect::from_size(VEHICLE);
    let disc = Dp::new(48.0);
    let post = Dp::new(16.0);
    let disc_column = Dp::new(64.0);
    let margin = Dp::new(8.0);
    for placement in PLACEMENTS {
        let mut shown = with_slots(placement, three_slots())?;

        assert_eq!(shown.long_press(Part::HomeSlot { place: 1 })?, []);
        assert!(shown.menu.is_open(), "{placement:?}");
        assert!(shown.composes(Part::HomeSlotMenu), "{placement:?}");
        assert!(shown.composes(Part::HomeSlotMenuRemove), "{placement:?}");

        let slot = shown.bounds(Part::HomeSlot { place: 1 })?;
        let menu = shown.bounds(Part::HomeSlotMenu)?;
        assert!(encloses(screen, menu), "{placement:?}: {menu:?}");
        let disc_top = slot.y + (slot.height - disc) / 2.0;
        let disc_bottom = disc_top + disc;
        let disc_center_x = slot.x + slot.width / 2.0;
        let above = menu.y + menu.height + post == disc_top;
        let below = menu.y == disc_bottom + post;
        assert!(
            above || below,
            "{placement:?}: menu={menu:?} slot={slot:?} disc=({disc_top:?}..{disc_bottom:?})"
        );
        if disc_center_x <= screen.width / 2.0 {
            let expected_x = (disc_center_x - disc_column / 2.0).max(margin);
            assert_eq!(menu.x, expected_x, "{placement:?}: {menu:?} {slot:?}");
        } else {
            let expected_end = (disc_center_x + disc_column / 2.0).min(screen.width - margin);
            assert_eq!(
                menu.x + menu.width,
                expected_end,
                "{placement:?}: {menu:?} {slot:?}"
            );
        }
        assert!(
            menu.x <= disc_center_x && disc_center_x <= menu.x + menu.width,
            "{placement:?}: post off plate: menu={menu:?} disc_center_x={disc_center_x:?}"
        );

        assert_eq!(
            shown.tap(Part::HomeSlotMenuRemove)?,
            [TaskbarAction::RemoveHomeApp("Gallery")],
            "{placement:?}"
        );
        shown.screen.settle(MOTION_SETTLES_WITHIN)?;
        assert!(!shown.menu.is_open(), "{placement:?}");
        assert!(!shown.composes(Part::HomeSlotMenu), "{placement:?}");
    }
    Ok(())
}

#[test]
fn tapping_outside_escape_and_closing_externally_dismiss_the_home_slot_menu() -> TestResult {
    let mut shown = with_slots((TaskbarEdge::Bottom, Side::Left), three_slots())?;

    assert_eq!(shown.long_press(Part::HomeSlot { place: 0 })?, []);
    assert!(shown.composes(Part::HomeSlotMenu));
    assert_eq!(shown.tap(Part::HomeSlotMenuVeil)?, []);
    shown.screen.settle(MOTION_SETTLES_WITHIN)?;
    assert!(!shown.composes(Part::HomeSlotMenu));

    assert_eq!(shown.long_press(Part::HomeSlot { place: 0 })?, []);
    assert!(shown.composes(Part::HomeSlotMenu));
    assert_eq!(shown.type_key(Key::Escape)?, []);
    assert!(!shown.composes(Part::HomeSlotMenu));

    assert_eq!(shown.long_press(Part::HomeSlot { place: 0 })?, []);
    assert!(shown.composes(Part::HomeSlotMenu));
    shown.menu.close();
    shown.screen.settle(MOTION_SETTLES_WITHIN)?;
    assert!(!shown.composes(Part::HomeSlotMenu));
    Ok(())
}

#[test]
fn a_templated_home_slot_draws_a_top_right_car_badge_and_regular_slots_draw_none() -> TestResult {
    let car = lavashell_lucide::CAR_FRONT.icon()?;
    let expected_outline = icon_outlines(car);
    let slots = vec![
        HomeSlot {
            badge: Some(AppBadge::TemplatedApp),
            ..slot("Navigator", SlotPresence::Focused, Some(image()))
        },
        slot("Maps", SlotPresence::Away, Some(image())),
    ];
    for placement in PLACEMENTS {
        let mut shown = with_slots(placement, slots.clone())?;
        assert!(
            shown.composes(Part::HomeSlotBadge { place: 0 }),
            "{placement:?}"
        );
        assert!(
            !shown.composes(Part::HomeSlotBadge { place: 1 }),
            "{placement:?}"
        );
        assert_eq!(
            name_of(&shown, 0)?.as_deref(),
            Some("Navigator, vehicle app"),
            "{placement:?}"
        );
        assert_eq!(
            name_of(&shown, 1)?.as_deref(),
            Some("Maps"),
            "{placement:?}"
        );

        let ring = shown.bounds(Part::HomeSlotRing { place: 0 })?;
        let badge = shown.bounds(Part::HomeSlotBadge { place: 0 })?;
        assert!(
            encloses(ring, badge),
            "{placement:?}: {badge:?} outside {ring:?}"
        );
        assert!(
            badge.center().x > ring.center().x && badge.center().y < ring.center().y,
            "{placement:?}: badge {badge:?} not in upper-right quadrant of {ring:?}"
        );
        assert!(
            shown.screen.path_bounds_inside(badge).is_some(),
            "{placement:?}: no badge glyph drawn inside {badge:?}"
        );
        assert_eq!(
            shown.screen.drawn_icon_paths(car),
            expected_outline,
            "{placement:?}"
        );

        let commands = shown.screen.commands();
        let colors = shown.theme.colors;
        let ring_stroke = stroke_index_around(&commands, ring, colors.primary);
        let badge_fill = fill_index_around(&commands, badge, colors.primary);
        let badge_border = stroke_index_around(&commands, badge, colors.surface);
        let badge_paths = icon_path_indices(&commands, car);
        assert!(
            matches!(
                (ring_stroke, badge_fill, badge_border),
                (Some(ring_at), Some(fill_at), Some(border_at))
                    if fill_at > ring_at && border_at > ring_at
            ),
            "{placement:?}: badge must paint over presence ring (ring={ring_stroke:?}, fill={badge_fill:?}, border={badge_border:?})"
        );
        assert_eq!(badge_paths.len(), expected_outline.len(), "{placement:?}");
        assert!(
            badge_paths
                .iter()
                .all(|&path_at| Some(path_at) > ring_stroke),
            "{placement:?}: badge icon paths must paint over presence ring (ring={ring_stroke:?}, paths={badge_paths:?})"
        );

        assert_eq!(shown.long_press(Part::HomeSlot { place: 0 })?, []);
        assert!(shown.composes(Part::HomeSlotMenuBadge), "{placement:?}");
        let menu_badge = shown.bounds(Part::HomeSlotMenuBadge)?;
        assert!(
            shown.screen.path_bounds_inside(menu_badge).is_some(),
            "{placement:?}: no badge glyph drawn inside menu badge {menu_badge:?}"
        );
        shown.menu.close();
        shown.screen.settle(MOTION_SETTLES_WITHIN)?;

        assert_eq!(shown.long_press(Part::HomeSlot { place: 1 })?, []);
        assert!(!shown.composes(Part::HomeSlotMenuBadge), "{placement:?}");
    }
    Ok(())
}

#[test]
fn a_home_slot_badge_scales_with_its_disc_while_held() -> TestResult {
    let slots = vec![HomeSlot {
        badge: Some(AppBadge::TemplatedApp),
        ..slot("Navigator", SlotPresence::Focused, Some(image()))
    }];
    let mut shown = with_slots((TaskbarEdge::Bottom, Side::Left), slots)?;
    let colors = shown.theme.colors;
    let slot_bounds = shown.bounds(Part::HomeSlot { place: 0 })?;
    let resting_badge = shown.bounds(Part::HomeSlotBadge { place: 0 })?;
    let Some(resting_disc) = shown
        .screen
        .fills_inside(slot_bounds)
        .into_iter()
        .find(|fill| fill.color == colors.app_disc)
        .map(|fill| fill.outline.rect)
    else {
        panic!("disc fill missing at rest inside {slot_bounds:?}");
    };
    let Some(resting_glyph) = shown.screen.path_bounds_inside(resting_badge) else {
        panic!("badge glyph missing at rest inside {resting_badge:?}");
    };

    shown
        .screen
        .touch_down(&Part::HomeSlot { place: 0 }.tag())?;
    shown.screen.advance(STATE_CHANGE)?;
    let pressed_fills = shown.screen.fills_inside(slot_bounds);
    let Some(pressed_disc) = pressed_fills
        .iter()
        .find(|fill| fill.color == colors.app_disc)
        .map(|fill| fill.outline.rect)
    else {
        panic!("disc fill missing while pressed inside {slot_bounds:?}");
    };
    let Some(pressed_badge) = pressed_fills
        .iter()
        .find(|fill| fill.color == colors.primary)
        .map(|fill| fill.outline.rect)
    else {
        panic!("badge fill missing while pressed inside {slot_bounds:?}");
    };
    let ratio = pressed_disc.width.get() / resting_disc.width.get();
    assert!(
        ratio <= HELD_PRESS_SCALE.get() + 1e-6,
        "disc did not shrink by held press scale: ratio={ratio}"
    );
    assert!(nearly_equal(
        pressed_badge.width,
        resting_badge.width * ratio
    ));
    assert!(nearly_equal(
        pressed_badge.height,
        resting_badge.height * ratio
    ));
    assert!(nearly_equal(
        pressed_badge.x + pressed_badge.width,
        pressed_disc.x + pressed_disc.width
    ));
    assert!(nearly_equal(pressed_badge.y, pressed_disc.y));
    assert!(
        shown
            .screen
            .has_stroke_around(pressed_badge, colors.surface),
        "badge border did not scale with disc to {pressed_badge:?}"
    );
    let Some(pressed_glyph) = shown.screen.path_bounds_inside(pressed_badge) else {
        panic!("badge glyph missing inside scaled bounds {pressed_badge:?}");
    };
    assert!(nearly_equal(
        pressed_glyph.width,
        resting_glyph.width * ratio
    ));
    assert!(nearly_equal(
        pressed_glyph.height,
        resting_glyph.height * ratio
    ));

    shown.screen.touch_up(&Part::HomeSlot { place: 0 }.tag())?;
    shown.screen.settle(STATE_CHANGE)?;
    assert!(
        shown
            .screen
            .has_stroke_around(resting_badge, colors.surface)
    );
    Ok(())
}
