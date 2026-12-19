// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::cell::RefCell;
use std::rc::Rc;

use lavashell_components::UiExt;
use lavashell_core::prelude::{
    Axis, Dp, FieldPresses, FieldText, Modifier, Rect, State, SurroundingText, TextAction,
    TextFieldOptions, TextHints, Ui,
};
use librehup_hosted_windows::{FieldId, ShownField};
use librehup_screens_taskbar::{Part as TaskbarPart, ScreenEdge, TaskbarDock};
use librehup_screens_templated_apps::Part as TemplatedAppPart;
use librehup_screens_test_support::Screen as ShownScreen;
use librehup_screens_theme::VehicleTheme;
use librehup_settings_core::{DisplayChoice, DisplaySettings, DriverSide, TaskbarEdge};
use librehup_shell_model::{
    HomeApp, HomeApps, HostedApp, IncludedAppKey, RememberedHomeApps, ShellWindow,
};
use librehup_templated_apps::{
    ItemList, Loadable, Screen as TemplatedScreen, ScreenId, SearchTemplate, SessionState,
    Template, TemplatedApp, TemplatedAppApiLevel, TemplatedAppCatalog, TemplatedAppId,
    TemplatedAppKind, Toast, ToastLength,
};
use librehup_vehicle_apps::{AppPage, CardSwitch, PageArea, VehicleApp};

use super::hosted_windows::{
    bottom_bar_on_the_left, frame_of, gallery, open_podcasts, page, vehicle_on_gallery_home,
    wide_pixels,
};
use super::{Listed, MOTION, TestError, TestResult, Vehicle, WIDE, nothing_on_home, theme};
use crate::VehiclePart;

struct BottomBarMetrics {
    floating_depth: Dp,
    thickness: Dp,
    floating_margin: Dp,
}

impl BottomBarMetrics {
    fn from_edge() -> Self {
        let floating_depth = ScreenEdge::Bottom.covered(TaskbarDock::Floating).bottom;
        let thickness = ScreenEdge::Bottom.covered(TaskbarDock::Docked).bottom;
        let floating_margin = (floating_depth - thickness) / 2.0;
        assert!(floating_depth > thickness);
        assert!(floating_margin > Dp::ZERO);
        Self {
            floating_depth,
            thickness,
            floating_margin,
        }
    }

    fn assert_floating(&self, island: Rect, content: Rect) {
        assert_eq!(island.height, self.thickness);
        assert_eq!(island.x, content.x + self.floating_margin);
        assert_eq!(
            island.x + island.width,
            content.x + content.width - self.floating_margin
        );
        assert_eq!(
            island.y + island.height,
            content.y + content.height - self.floating_margin
        );
    }

    fn assert_docked(&self, island: Rect, content: Rect) {
        assert_eq!(island.height, self.thickness);
        assert_eq!(island.x, content.x);
        assert_eq!(island.width, content.width);
        assert_eq!(island.y + island.height, content.y + content.height);
    }
}

fn home_search_field(id: i64) -> ShownField {
    ShownField {
        id: FieldId::new(id),
        presses: FieldPresses::default(),
        hints: TextHints {
            action: Some(TextAction::Search),
            ..TextHints::default()
        },
        multiline: false,
        text: FieldText::Surrounding(SurroundingText::at_end("")),
    }
}

#[test]
fn full_screen_hosted_app_docks_bottom_bar_and_keeps_docked_insets_when_launcher_opens()
-> TestResult {
    let metrics = BottomBarMetrics::from_edge();
    let mut vehicle = vehicle_on_gallery_home(WIDE)?;
    let content = WIDE.content()?;
    let home = ShellWindow::Home(HostedApp::Projected(gallery()));

    metrics.assert_floating(vehicle.bounds(&TaskbarPart::Island.tag())?, content);
    let home_frame = frame_of(&mut vehicle, &home)?;
    assert_eq!(
        f64::from(home_frame.insets.visible.bottom),
        wide_pixels(metrics.floating_depth)
    );
    assert_eq!(
        f64::from(home_frame.insets.stable.bottom),
        wide_pixels(metrics.floating_depth)
    );

    vehicle.open_launcher()?;
    metrics.assert_floating(vehicle.bounds(&TaskbarPart::Island.tag())?, content);
    vehicle.tap(&TaskbarPart::Launcher.tag())?;
    metrics.assert_floating(vehicle.bounds(&TaskbarPart::Island.tag())?, content);

    open_podcasts(&mut vehicle)?;
    metrics.assert_docked(vehicle.bounds(&TaskbarPart::Island.tag())?, content);
    assert_eq!(
        vehicle.bounds(&VehiclePart::Taskbar.tag())?.height,
        metrics.thickness
    );
    let app_frame = frame_of(&mut vehicle, &page(1))?;
    assert_eq!(
        f64::from(app_frame.insets.visible.bottom),
        wide_pixels(metrics.thickness)
    );
    assert_eq!(
        f64::from(app_frame.insets.stable.bottom),
        wide_pixels(metrics.thickness)
    );
    let covered_home = frame_of(&mut vehicle, &home)?;
    assert_eq!(
        f64::from(covered_home.insets.visible.bottom),
        wide_pixels(metrics.floating_depth)
    );

    vehicle.open_launcher()?;
    metrics.assert_floating(vehicle.bounds(&TaskbarPart::Island.tag())?, content);
    let app_under_launcher = frame_of(&mut vehicle, &page(1))?;
    assert_eq!(
        f64::from(app_under_launcher.insets.visible.bottom),
        wide_pixels(metrics.thickness)
    );
    assert_eq!(
        f64::from(app_under_launcher.insets.stable.bottom),
        wide_pixels(metrics.thickness)
    );

    open_podcasts(&mut vehicle)?;
    metrics.assert_docked(vehicle.bounds(&TaskbarPart::Island.tag())?, content);
    let app_resumed = frame_of(&mut vehicle, &page(1))?;
    assert_eq!(app_resumed.insets, app_frame.insets);

    vehicle.tap(&TaskbarPart::Launcher.tag())?;
    metrics.assert_floating(vehicle.bounds(&TaskbarPart::Island.tag())?, content);
    Ok(())
}

struct RecordingPage {
    recorded: Rc<RefCell<Option<PageArea>>>,
    text: State<String>,
}

const PROBE_FIELD: &str = "probe-field";

impl AppPage for RecordingPage {
    fn compose(&self, ui: &mut Ui, _: &VehicleTheme, area: &PageArea, _: Option<&CardSwitch>) {
        *self.recorded.borrow_mut() = Some(*area);
        let text = self.text.clone();
        ui.layout(
            Axis::Vertical,
            Modifier::new().fill_max_width().fill_max_height(),
            |ui| {
                ui.space(Modifier::new());
                ui.text_field(
                    self.text.get(),
                    TextFieldOptions::default(),
                    Modifier::new()
                        .tag(PROBE_FIELD)
                        .fill_max_width()
                        .height(Dp::new(56.0)),
                    move |typed| text.set(typed),
                );
                ui.spacer(Dp::ZERO, area.covered.bottom, Modifier::new());
            },
        );
    }
}

#[test]
fn included_full_screen_app_receives_docked_insets_and_stable_keyboard_spacer() -> TestResult {
    let metrics = BottomBarMetrics::from_edge();
    let recorded = Rc::new(RefCell::new(None));
    let app_key = IncludedAppKey::new("probe");
    let probe = VehicleApp {
        name: "Probe",
        icon: lavashell_lucide::GAUGE.icon()?,
        page: Box::new(RecordingPage {
            recorded: Rc::clone(&recorded),
            text: State::new(String::new()),
        }),
        card: None,
        home: Some(app_key.clone()),
    };
    let home_app = HomeApp::Included(app_key);
    let home_apps = HomeApps::restored(RememberedHomeApps {
        listed: vec![home_app.clone()],
        removed: Vec::new(),
        active: Some(home_app),
        hidden: false,
    });
    let listed = Listed {
        apps: vec![probe],
        activities: Vec::new(),
        cards_on_home: nothing_on_home(),
        home_apps,
    };
    let mut vehicle = Vehicle::listing(WIDE, bottom_bar_on_the_left(), listed)?;
    let content = WIDE.content()?;

    metrics.assert_floating(vehicle.bounds(&TaskbarPart::Island.tag())?, content);
    let home_area = (*recorded.borrow()).ok_or(TestError::NotListed("probe home".to_owned()))?;
    assert_eq!(home_area.covered.bottom, metrics.floating_depth);

    vehicle.open_launcher()?;
    metrics.assert_floating(vehicle.bounds(&TaskbarPart::Island.tag())?, content);
    vehicle.tap(&vehicle.app_tag("Probe")?)?;
    metrics.assert_docked(vehicle.bounds(&TaskbarPart::Island.tag())?, content);
    let cover_area = (*recorded.borrow()).ok_or(TestError::NotListed("probe cover".to_owned()))?;
    assert_eq!(cover_area.covered.bottom, metrics.thickness);
    assert_eq!(
        cover_area.content.bottom,
        metrics.thickness + theme().spacing.gap
    );

    vehicle.tap(&PROBE_FIELD)?;
    vehicle.settle()?;
    let panel = vehicle.panel().ok_or(TestError::NoKeyboard)?;
    let field_before = vehicle.bounds(&PROBE_FIELD)?;
    assert_eq!(field_before.y + field_before.height, panel.y);
    vehicle
        .screen
        .inputs
        .windows
        .update(librehup_shell_model::WindowState::show_launcher);
    vehicle.shown.frame()?;
    if let Some(field_during) = vehicle.shown.view().bounds_of(&PROBE_FIELD) {
        assert!(
            ((field_during.y + field_during.height) - panel.y)
                .get()
                .abs()
                <= 0.01,
            "keyboard spacer jumped when launcher opened: field={field_during:?}, panel={panel:?}"
        );
    }
    vehicle.settle()?;
    assert!(!vehicle.keyboard_shown());
    metrics.assert_floating(vehicle.bounds(&TaskbarPart::Island.tag())?, content);
    vehicle.tap(&vehicle.app_tag("Probe")?)?;
    metrics.assert_docked(vehicle.bounds(&TaskbarPart::Island.tag())?, content);
    Ok(())
}

#[test]
fn templated_full_screen_app_docks_bottom_bar_and_receives_docked_insets() -> TestResult {
    let metrics = BottomBarMetrics::from_edge();
    let mut vehicle = Vehicle::new(WIDE, bottom_bar_on_the_left())?;
    let content = WIDE.content()?;
    let nav = TemplatedAppId::new("org.example.nav", "org.example.nav.CarService");
    let screen = TemplatedScreen {
        id: ScreenId::new("search"),
        step: 1,
        stack_depth: 1,
        template: Template::Search(SearchTemplate {
            header_action: None,
            initial_text: String::new(),
            hint: None,
            results: Loadable::Loaded(ItemList::of(Vec::new())),
            action_strip: None,
            shows_keyboard_first: false,
        }),
    };
    let mut catalog = TemplatedAppCatalog::new();
    catalog.add(TemplatedApp {
        session: SessionState::Hosted {
            api_level: TemplatedAppApiLevel::new(7),
        },
        screen: Some(screen),
        toast: Some(Toast {
            text: "Ready".to_owned(),
            length: ToastLength::Long,
        }),
        ..TemplatedApp::binding(nav.clone(), "Nav", vec![TemplatedAppKind::Navigation])
    });
    vehicle.screen.set_templated_apps(catalog);
    vehicle.screen.open_templated_app(nav);
    vehicle.settle()?;
    metrics.assert_docked(vehicle.bounds(&TaskbarPart::Island.tag())?, content);
    let toast = vehicle.bounds(&TemplatedAppPart::Toast.tag())?;
    assert_eq!(
        toast.y + toast.height,
        content.y + content.height - metrics.thickness - theme().spacing.page
    );

    vehicle.tap(&TaskbarPart::Launcher.tag())?;
    metrics.assert_floating(vehicle.bounds(&TaskbarPart::Island.tag())?, content);
    Ok(())
}

#[test]
fn keyboard_handoff_on_floating_bottom_bar_opens_and_returns_without_flash_or_jump() -> TestResult {
    let metrics = BottomBarMetrics::from_edge();
    let mut vehicle = vehicle_on_gallery_home(WIDE)?;
    let content = WIDE.content()?;
    let home = ShellWindow::Home(HostedApp::Projected(gallery()));
    let resting_island = vehicle.bounds(&TaskbarPart::Island.tag())?;
    metrics.assert_floating(resting_island, content);

    let check_handoff_frames = |vehicle: &mut Vehicle, phase: &str| -> TestResult {
        let mut saw_returning_island = false;
        for _ in 0..ShownScreen::frames_in(MOTION) {
            vehicle.shown.frame()?;
            let has_panel = vehicle.panel().is_some();
            let island = vehicle.shown.view().bounds_of(&TaskbarPart::Island.tag());
            assert!(
                !(has_panel && island.is_some()),
                "{phase}: floating island and keyboard panel must never coexist"
            );
            assert!(
                has_panel || island.is_some(),
                "{phase}: either keyboard panel or floating island must hold shared glass"
            );
            if phase == "closing"
                && let Some(island_rect) = island
            {
                saw_returning_island = true;
                assert!(
                    island_rect.y <= resting_island.y + Dp::new(0.01),
                    "{phase}: returning floating island {island_rect:?} dipped below {resting_island:?}"
                );
            }
        }
        if phase == "closing" {
            assert!(
                saw_returning_island,
                "floating taskbar island never returned"
            );
        }
        Ok(())
    };

    vehicle
        .screen
        .set_text_field(home.clone(), Some(home_search_field(1)));
    check_handoff_frames(&mut vehicle, "opening")?;
    assert!(vehicle.keyboard_shown());
    let panel = vehicle.panel().ok_or(TestError::NoKeyboard)?;
    assert_eq!(panel.y + panel.height, content.y + content.height);
    let open_home = frame_of(&mut vehicle, &home)?;
    assert_eq!(
        f64::from(open_home.insets.stable.bottom),
        wide_pixels(metrics.floating_depth)
    );

    let hide = vehicle.key("Hide keyboard")?.center();
    vehicle.shown.tap_at(hide);
    check_handoff_frames(&mut vehicle, "closing")?;
    assert!(!vehicle.keyboard_shown());
    assert_eq!(vehicle.bounds(&TaskbarPart::Island.tag())?, resting_island);
    let closed_home = frame_of(&mut vehicle, &home)?;
    assert_eq!(
        f64::from(closed_home.insets.visible.bottom),
        wide_pixels(metrics.floating_depth)
    );
    Ok(())
}

#[test]
fn opening_an_app_on_a_side_rail_keeps_bar_bounds_and_insets_unchanged() -> TestResult {
    let side = DisplaySettings::default()
        .with(DisplayChoice::TaskbarEdge(TaskbarEdge::Side))
        .with(DisplayChoice::DriverSide(DriverSide::Left));
    let mut vehicle = Vehicle::new(WIDE, side)?;
    let floating_island = vehicle.bounds(&TaskbarPart::Island.tag())?;
    let floating_taskbar = vehicle.bounds(&VehiclePart::Taskbar.tag())?;
    let expected_left = ScreenEdge::Left.covered(TaskbarDock::Floating).left;
    assert_eq!(floating_taskbar.width, expected_left);

    vehicle.open_settings()?;
    assert_eq!(vehicle.bounds(&TaskbarPart::Island.tag())?, floating_island);
    assert_eq!(
        vehicle.bounds(&VehiclePart::Taskbar.tag())?,
        floating_taskbar
    );
    Ok(())
}
