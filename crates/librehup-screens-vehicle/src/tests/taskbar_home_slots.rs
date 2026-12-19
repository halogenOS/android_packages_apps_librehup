// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::{
    Dp, FieldPresses, FieldText, Rect, SurroundingText, TextCommand, TextHints,
};
use librehup_hosted_windows::{FieldId, FieldRequest, ShownField};
use librehup_projection_api::ShellKey;
use librehup_screens_launcher::ProjectedApp;
use librehup_screens_taskbar::Part as TaskbarPart;
use librehup_screens_templated_apps::Part as TemplatedAppPart;
use librehup_screens_test_support::encloses;
use librehup_settings_core::{DisplayChoice, DisplaySettings, DriverSide, TaskbarEdge};
use librehup_shell_model::{HomeApp, HomeAppsChange, HostedApp, ProviderId, ShellWindow};
use librehup_templated_apps::{
    ItemList, Loadable, Screen as TemplatedScreen, ScreenId, SearchTemplate, SessionState,
    Template, TemplatedApp, TemplatedAppApiLevel, TemplatedAppCatalog, TemplatedAppId,
    TemplatedAppInteraction, TemplatedAppKind,
};

use super::{TestError, TestResult, Vehicle, WIDE, hosted_change};
use crate::VehiclePart;

fn maps() -> ProviderId {
    ProviderId::new("org.example.maps/org.example.maps.ProjectedApp")
}

fn transit() -> ProviderId {
    ProviderId::new("org.example.transit/org.example.transit.ProjectedApp")
}

fn listed(provider: ProviderId, label: &str) -> ProjectedApp {
    ProjectedApp {
        provider,
        label: label.to_owned(),
        icon: None,
        opens_full_screen: false,
        offers_home: true,
    }
}

fn slot(place: usize) -> String {
    TaskbarPart::HomeSlot { place }.tag()
}

fn bottom_bar() -> DisplaySettings {
    DisplaySettings::default().with(DisplayChoice::TaskbarEdge(TaskbarEdge::Bottom))
}

fn vehicle_offering_maps_and_transit() -> Result<Vehicle, TestError> {
    vehicle_shown_with(bottom_bar())
}

fn vehicle_shown_with(display: DisplaySettings) -> Result<Vehicle, TestError> {
    let mut vehicle = Vehicle::new(WIDE, display)?;
    vehicle
        .screen
        .set_projected_apps(vec![listed(maps(), "Maps"), listed(transit(), "Transit")]);
    vehicle.screen.set_offered_homes(vec![maps(), transit()]);
    vehicle
        .home_apps
        .change(hosted_change(HomeAppsChange::Add(HostedApp::Projected(
            maps(),
        ))));
    vehicle
        .home_apps
        .change(hosted_change(HomeAppsChange::Add(HostedApp::Projected(
            transit(),
        ))));
    vehicle.settle()?;
    Ok(vehicle)
}

impl Vehicle {
    fn slot_selected(&self, place: usize) -> Result<Option<bool>, TestError> {
        let bounds = self.bounds(&slot(place))?;
        let nodes = self.shown.view().accessibility().nodes.values();
        Ok((nodes.filter(|node| node.bounds == bounds)).find_map(|node| node.state.selected))
    }

    fn home_held(&mut self) -> Result<Vec<ShellWindow<HostedApp>>, TestError> {
        let frames = self.hosted_frames()?;
        Ok((frames.into_iter())
            .filter(|frame| frame.shown && matches!(frame.window, ShellWindow::Home(_)))
            .map(|frame| frame.window)
            .collect())
    }
}

#[test]
fn each_app_offering_home_gets_a_slot_named_as_the_device_names_it() -> TestResult {
    let vehicle = vehicle_offering_maps_and_transit()?;

    assert_eq!(vehicle.accessible_name(&slot(0))?.as_deref(), Some("Maps"));
    assert_eq!(
        vehicle.accessible_name(&slot(1))?.as_deref(),
        Some("Transit")
    );
    assert!(!vehicle.composes(&slot(2)));
    Ok(())
}

#[test]
fn the_slot_of_the_app_home_shows_in_front_is_selected() -> TestResult {
    let mut vehicle = vehicle_offering_maps_and_transit()?;
    assert_eq!(vehicle.slot_selected(0)?, Some(true));
    assert_eq!(vehicle.slot_selected(1)?, Some(false));

    vehicle.open_settings()?;
    assert_eq!(vehicle.slot_selected(0)?, Some(false));
    vehicle.open_launcher()?;
    assert_eq!(vehicle.slot_selected(0)?, Some(false));
    Ok(())
}

#[test]
fn a_tap_on_a_slot_selects_its_app_and_brings_home_to_the_front() -> TestResult {
    let mut vehicle = vehicle_offering_maps_and_transit()?;
    vehicle.open_settings()?;

    vehicle.tap(&slot(1))?;
    vehicle.settle()?;

    assert_eq!(
        vehicle.home_held()?,
        [ShellWindow::Home(HostedApp::Projected(transit()))]
    );
    assert!(vehicle.composes(&VehiclePart::Cards.tag()));
    assert_eq!(vehicle.slot_selected(1)?, Some(true));
    let kept = vehicle.kept_home_apps.borrow().last().cloned();
    let active = kept.and_then(|apps| apps.active().cloned());
    assert_eq!(
        active,
        Some(HomeApp::Hosted(HostedApp::Projected(transit())))
    );
    Ok(())
}

#[test]
fn a_tap_on_a_slot_shows_a_hidden_home_again() -> TestResult {
    let mut vehicle = vehicle_offering_maps_and_transit()?;
    vehicle.home_apps.change(HomeAppsChange::Hide);
    vehicle.settle()?;
    assert_eq!(vehicle.home_held()?, []);
    assert_eq!(vehicle.slot_selected(0)?, Some(false));

    vehicle.tap(&slot(0))?;
    vehicle.settle()?;

    assert_eq!(
        vehicle.home_held()?,
        [ShellWindow::Home(HostedApp::Projected(maps()))]
    );
    assert_eq!(vehicle.slot_selected(0)?, Some(true));
    Ok(())
}

#[test]
fn the_first_slot_lies_next_to_the_launcher_for_either_driver_and_taskbar_edge() -> TestResult {
    for side in [DriverSide::Left, DriverSide::Right] {
        for edge in [TaskbarEdge::Bottom, TaskbarEdge::Side] {
            let display = (DisplaySettings::default())
                .with(DisplayChoice::DriverSide(side))
                .with(DisplayChoice::TaskbarEdge(edge));
            let vehicle = vehicle_shown_with(display)?;
            let launcher = vehicle.bounds(&TaskbarPart::Launcher.tag())?;
            let away = |slot: Rect| (slot.x - launcher.x).abs() + (slot.y - launcher.y).abs();
            let (first, second) = (vehicle.bounds(&slot(0))?, vehicle.bounds(&slot(1))?);
            assert!(away(first) < away(second), "{side:?} {edge:?}");
        }
    }
    Ok(())
}

#[test]
fn a_long_press_on_a_taskbar_home_slot_opens_a_menu_that_removes_it_from_home() -> TestResult {
    let content = WIDE.content()?;
    let disc = Dp::new(48.0);
    let post = Dp::new(16.0);
    let disc_column = Dp::new(64.0);
    let margin = Dp::new(8.0);
    let placements = [
        (TaskbarEdge::Bottom, DriverSide::Left),
        (TaskbarEdge::Bottom, DriverSide::Right),
        (TaskbarEdge::Side, DriverSide::Left),
        (TaskbarEdge::Side, DriverSide::Right),
    ];
    for (edge, driver_side) in placements {
        let display = DisplaySettings::default()
            .with(DisplayChoice::TaskbarEdge(edge))
            .with(DisplayChoice::DriverSide(driver_side));
        let mut vehicle = vehicle_shown_with(display)?;

        vehicle.long_press(&slot(1))?;

        assert!(
            vehicle.composes(&TaskbarPart::HomeSlotMenu.tag()),
            "{edge:?} {driver_side:?}"
        );
        assert!(
            vehicle.composes(&TaskbarPart::HomeSlotMenuRemove.tag()),
            "{edge:?} {driver_side:?}"
        );
        assert_eq!(
            vehicle.home_held()?,
            [ShellWindow::Home(HostedApp::Projected(maps()))],
            "lifting after long press must not switch home app ({edge:?} {driver_side:?})"
        );

        let slot_bounds = vehicle.bounds(&slot(1))?;
        let menu = vehicle.bounds(&TaskbarPart::HomeSlotMenu.tag())?;
        assert!(
            encloses(content, menu),
            "{edge:?} {driver_side:?}: content={content:?} menu={menu:?}"
        );
        let disc_top = slot_bounds.y + (slot_bounds.height - disc) / 2.0;
        let disc_bottom = disc_top + disc;
        let disc_center_x = slot_bounds.x + slot_bounds.width / 2.0;
        let above = menu.y + menu.height + post == disc_top;
        let below = menu.y == disc_bottom + post;
        assert!(
            above || below,
            "{edge:?} {driver_side:?}: menu={menu:?} slot={slot_bounds:?} disc=({disc_top:?}..{disc_bottom:?})"
        );
        let bounds_center_x = content.x + content.width / 2.0;
        if disc_center_x <= bounds_center_x {
            let expected_x = (disc_center_x - disc_column / 2.0).max(content.x + margin);
            assert_eq!(menu.x, expected_x, "{edge:?} {driver_side:?}: {menu:?}");
        } else {
            let expected_end =
                (disc_center_x + disc_column / 2.0).min(content.x + content.width - margin);
            assert_eq!(
                menu.x + menu.width,
                expected_end,
                "{edge:?} {driver_side:?}: {menu:?}"
            );
        }
        assert!(
            menu.x <= disc_center_x && disc_center_x <= menu.x + menu.width,
            "{edge:?} {driver_side:?}: post off plate: menu={menu:?} disc_center_x={disc_center_x:?}"
        );

        vehicle.tap(&TaskbarPart::HomeSlotMenuRemove.tag())?;
        vehicle.settle()?;

        assert!(
            !vehicle.composes(&TaskbarPart::HomeSlotMenu.tag()),
            "{edge:?} {driver_side:?}"
        );
        assert!(vehicle.composes(&slot(0)), "{edge:?} {driver_side:?}");
        assert!(!vehicle.composes(&slot(1)), "{edge:?} {driver_side:?}");
    }
    Ok(())
}

#[test]
fn removing_the_last_home_slot_leaves_home_to_the_cards() -> TestResult {
    let mut vehicle = Vehicle::new(WIDE, bottom_bar())?;
    vehicle
        .screen
        .set_projected_apps(vec![listed(maps(), "Maps")]);
    vehicle.screen.set_offered_homes(vec![maps()]);
    vehicle
        .home_apps
        .change(hosted_change(HomeAppsChange::Add(HostedApp::Projected(
            maps(),
        ))));
    vehicle.settle()?;
    assert_eq!(
        vehicle.home_held()?,
        [ShellWindow::Home(HostedApp::Projected(maps()))]
    );

    vehicle.long_press(&slot(0))?;
    vehicle.tap(&TaskbarPart::HomeSlotMenuRemove.tag())?;
    vehicle.settle()?;

    assert!(!vehicle.composes(&TaskbarPart::HomeSlotMenu.tag()));
    assert!(!vehicle.composes(&TaskbarPart::HomeSlots.tag()));
    assert!(!vehicle.composes(&slot(0)));
    assert_eq!(vehicle.home_held()?, []);
    vehicle.home_apps.with(|apps| {
        assert_eq!(apps.listed(), []);
        assert_eq!(
            apps.removed(),
            [HomeApp::Hosted(HostedApp::Projected(maps()))]
        );
    });
    assert_eq!(
        vehicle.bounds(&VehiclePart::Cards.tag())?.width,
        WIDE.content()?.width
    );
    Ok(())
}

#[test]
fn back_closes_the_taskbar_home_slot_menu_without_switching() -> TestResult {
    let mut vehicle = vehicle_offering_maps_and_transit()?;

    vehicle.long_press(&slot(1))?;
    assert!(vehicle.composes(&TaskbarPart::HomeSlotMenu.tag()));
    vehicle.screen.press_key(ShellKey::Back);
    vehicle.settle()?;
    assert!(!vehicle.composes(&TaskbarPart::HomeSlotMenu.tag()));
    assert!(vehicle.composes(&slot(1)));
    assert_eq!(
        vehicle.home_held()?,
        [ShellWindow::Home(HostedApp::Projected(maps()))]
    );
    Ok(())
}

#[test]
fn opening_a_hosted_text_field_closes_the_taskbar_home_slot_menu_and_accepts_keyboard_taps()
-> TestResult {
    for edge in [TaskbarEdge::Bottom, TaskbarEdge::Side] {
        let display = DisplaySettings::default().with(DisplayChoice::TaskbarEdge(edge));
        let mut vehicle = vehicle_shown_with(display)?;
        vehicle.long_press(&slot(0))?;
        assert!(
            vehicle.composes(&TaskbarPart::HomeSlotMenu.tag()),
            "{edge:?}"
        );

        let home_window = ShellWindow::Home(HostedApp::Projected(maps()));
        let field = ShownField {
            id: FieldId::new(1),
            presses: FieldPresses::default(),
            hints: TextHints::default(),
            multiline: false,
            text: FieldText::Surrounding(SurroundingText::at_end("")),
        };
        vehicle
            .screen
            .set_text_field(home_window.clone(), Some(field));
        vehicle.settle()?;

        assert!(
            !vehicle.composes(&TaskbarPart::HomeSlotMenu.tag()),
            "{edge:?}"
        );
        assert!(
            !vehicle.composes(&TaskbarPart::HomeSlotMenuVeil.tag()),
            "{edge:?}"
        );
        assert!(vehicle.keyboard_shown(), "{edge:?}");

        vehicle.press_keys(&["a"])?;
        assert_eq!(
            vehicle.field_requests.take(),
            [(
                home_window.clone(),
                FieldId::new(1),
                FieldRequest::Edit(TextCommand::Commit("a".to_owned()))
            )],
            "{edge:?}"
        );

        if edge == TaskbarEdge::Side {
            vehicle.long_press(&slot(0))?;
            vehicle.settle()?;
            assert!(!vehicle.composes(&TaskbarPart::HomeSlotMenu.tag()));
            assert!(!vehicle.composes(&TaskbarPart::HomeSlotMenuVeil.tag()));
            assert!(vehicle.keyboard_shown());
            vehicle.press_keys(&["b"])?;
            assert_eq!(
                vehicle.field_requests.take(),
                [(
                    home_window,
                    FieldId::new(1),
                    FieldRequest::Edit(TextCommand::Commit("b".to_owned()))
                )]
            );
        }
    }
    Ok(())
}

#[test]
fn own_text_field_and_taskbar_home_slot_menu_never_coexist_to_block_keyboard_taps() -> TestResult {
    let nav_app = TemplatedAppId::new("org.example.nav", "org.example.nav.NavCarAppService");
    let display = DisplaySettings::default().with(DisplayChoice::TaskbarEdge(TaskbarEdge::Side));
    let mut vehicle = vehicle_shown_with(display)?;
    let mut catalog = TemplatedAppCatalog::new();
    catalog.add(TemplatedApp {
        session: SessionState::Hosted {
            api_level: TemplatedAppApiLevel::new(7),
        },
        screen: Some(TemplatedScreen {
            id: ScreenId::new("search"),
            step: 1,
            stack_depth: 1,
            template: Template::Search(SearchTemplate {
                header_action: None,
                initial_text: String::new(),
                hint: Some("Search places".to_owned()),
                results: Loadable::Loaded(ItemList::of(Vec::new())),
                action_strip: None,
                shows_keyboard_first: false,
            }),
        }),
        ..TemplatedApp::binding(
            nav_app.clone(),
            "Navigator",
            vec![TemplatedAppKind::Navigation],
        )
    });
    vehicle.screen.set_templated_apps(catalog);
    vehicle.screen.open_templated_app(nav_app.clone());
    vehicle.settle()?;

    vehicle.tap(&TemplatedAppPart::SearchField.tag())?;
    vehicle.settle()?;
    assert!(vehicle.keyboard_shown());

    vehicle.long_press(&slot(0))?;
    vehicle.settle()?;
    assert!(!vehicle.keyboard_shown());
    assert!(vehicle.composes(&TaskbarPart::HomeSlotMenu.tag()));

    vehicle.screen.press_key(ShellKey::Back);
    vehicle.settle()?;
    assert!(!vehicle.composes(&TaskbarPart::HomeSlotMenu.tag()));

    vehicle.tap(&TemplatedAppPart::SearchField.tag())?;
    vehicle.settle()?;
    assert!(vehicle.keyboard_shown());
    assert!(!vehicle.composes(&TaskbarPart::HomeSlotMenuVeil.tag()));

    vehicle.press_keys(&["o"])?;
    assert_eq!(
        vehicle.interactions_sent.take(),
        [(
            nav_app,
            TemplatedAppInteraction::SearchTextChanged("o".to_owned())
        )]
    );
    Ok(())
}
