// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_components::UiExt;
use lavashell_core::prelude::{Modifier, Ui};
use librehup_projection_api::ShellKey;
use librehup_screens_launcher::MenuEntry;
use librehup_screens_taskbar::Part as TaskbarPart;
use librehup_screens_theme::VehicleTheme;
use librehup_shell_model::{HomeApp, HomeApps, IncludedAppKey};
use librehup_vehicle_apps::{AppPage, CardSwitch, PageArea, VehicleApp};

use super::hosted_windows::bottom_bar_on_the_left;
use super::{Listed, TestError, TestResult, Vehicle, WIDE, menu_entry, nothing_on_home};

const DASHBOARD: &str = "Dashboard";
const DASHBOARD_PAGE: &str = "dashboard-page";
const DASHBOARD_KEY: &str = "dashboard";

struct TaggedPage;

impl AppPage for TaggedPage {
    fn compose(&self, ui: &mut Ui, _: &VehicleTheme, _: &PageArea, _: Option<&CardSwitch>) {
        ui.space(Modifier::new().tag(DASHBOARD_PAGE));
    }
}

fn dashboard() -> Result<VehicleApp, TestError> {
    Ok(VehicleApp {
        name: DASHBOARD,
        icon: lavashell_lucide::GAUGE.icon()?,
        page: Box::new(TaggedPage),
        card: None,
        home: Some(IncludedAppKey::new(DASHBOARD_KEY)),
    })
}

fn vehicle_with_dashboard() -> Result<Vehicle, TestError> {
    let listed = Listed {
        apps: vec![dashboard()?],
        activities: Vec::new(),
        cards_on_home: nothing_on_home(),
        home_apps: HomeApps::new(),
    };
    let mut vehicle = Vehicle::listing(WIDE, bottom_bar_on_the_left(), listed)?;
    vehicle.settle()?;
    Ok(vehicle)
}

#[test]
fn an_app_of_the_vehicle_screen_added_to_home_from_the_launcher_fills_home_with_its_page()
-> TestResult {
    let mut vehicle = vehicle_with_dashboard()?;
    assert!(!vehicle.composes(&DASHBOARD_PAGE));

    vehicle.open_launcher()?;
    vehicle.long_press(&vehicle.app_tag(DASHBOARD)?)?;
    vehicle.tap(&menu_entry(MenuEntry::AddToHome))?;
    vehicle.settle()?;
    vehicle.screen.press_key(ShellKey::Back);
    vehicle.settle()?;

    let home = HomeApp::Included(IncludedAppKey::new(DASHBOARD_KEY));
    assert_eq!(
        vehicle.home_apps.with(|apps| apps.listed().to_vec()),
        std::slice::from_ref(&home)
    );
    let kept = vehicle.kept_home_apps.borrow().last().cloned();
    assert_eq!(kept.map(|apps| apps.listed().to_vec()), Some(vec![home]));
    assert!(vehicle.composes(&DASHBOARD_PAGE));
    assert!(vehicle.composes(&TaskbarPart::HomeSlot { place: 0 }.tag()));
    Ok(())
}
