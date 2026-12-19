// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_projection_api::ShellKey;
use librehup_screens_launcher::{MenuEntry, Part as LauncherPart, ProjectedApp, ProjectedPlace};
use librehup_screens_taskbar::Part as TaskbarPart;
use librehup_settings_core::{DisplayChoice, DisplaySettings, TaskbarEdge};
use librehup_shell_model::{HostedApp, PageNumber, ProviderId, ShellWindow, WindowRequest};

use super::{MOTION, TestError, TestResult, Vehicle, menu_entry};
use crate::VehiclePart;

fn transit() -> ProviderId {
    ProviderId::new("org.example.transit/org.example.transit.ProjectedApp")
}

fn radar() -> ProviderId {
    ProviderId::new("org.example.radar/org.example.radar.ProjectedApp")
}

fn transit_page() -> ShellWindow<HostedApp> {
    ShellWindow::Page {
        app: HostedApp::Projected(transit()),
        page: PageNumber::new(1),
    }
}

fn projected(provider: ProviderId, label: &str, opens_full_screen: bool) -> ProjectedApp {
    ProjectedApp {
        provider,
        label: label.to_owned(),
        icon: None,
        opens_full_screen,
        offers_home: false,
    }
}

fn vehicle_projecting(apps: Vec<ProjectedApp>) -> Result<Vehicle, TestError> {
    let bottom_bar =
        DisplaySettings::default().with(DisplayChoice::TaskbarEdge(TaskbarEdge::Bottom));
    let mut vehicle = Vehicle::new(super::WIDE, bottom_bar)?;
    vehicle.screen.set_projected_apps(apps);
    vehicle.settle()?;
    Ok(vehicle)
}

impl Vehicle {
    fn projected_entry(&self, provider: &ProviderId) -> Result<String, TestError> {
        let place = self.screen.inputs.projected_apps.with(|apps| {
            (apps.iter())
                .find(|(_, app)| app.provider == *provider)
                .map(|(place, _)| place)
        });
        let place: ProjectedPlace =
            place.ok_or_else(|| TestError::NotListed(provider.to_string()))?;
        Ok(LauncherPart::Projected(place).tag())
    }

    fn projected_page_shown(&mut self) -> Result<bool, TestError> {
        let frames = self.hosted_frames()?;
        Ok((frames.iter()).any(|frame| frame.shown && frame.window == transit_page()))
    }

    fn open_transit_as_the_device_grants_it(&mut self) -> TestResult {
        let opened = self.projected_opened.take();
        assert_eq!(opened, [transit()]);
        let refused = self
            .screen
            .apply_window_requests(vec![WindowRequest::OpenApp {
                app: transit(),
                first_page: PageNumber::new(1),
            }]);
        assert!(refused.is_empty(), "{refused:?}");
        self.settle()
    }
}

#[test]
fn the_launcher_lists_only_the_projected_apps_that_open_full_screen_under_their_names() -> TestResult
{
    let mut vehicle = vehicle_projecting(vec![
        projected(transit(), "Transit", true),
        projected(radar(), "Radar", false),
    ])?;
    vehicle.open_launcher()?;

    let entry = vehicle.projected_entry(&transit())?;
    assert_eq!(vehicle.accessible_name(&entry)?.as_deref(), Some("Transit"));
    let radar = vehicle.projected_entry(&radar())?;
    assert!(!vehicle.composes(&radar));
    Ok(())
}

#[test]
fn a_tap_asks_the_device_for_the_app_which_opens_full_screen_once_granted() -> TestResult {
    let mut vehicle = vehicle_projecting(vec![projected(transit(), "Transit", true)])?;
    vehicle.open_launcher()?;

    vehicle.tap(&vehicle.projected_entry(&transit())?)?;
    assert!(!vehicle.projected_page_shown()?);
    vehicle.open_transit_as_the_device_grants_it()?;

    assert!(vehicle.projected_page_shown()?);
    assert!(!vehicle.composes(&LauncherPart::Card.tag()));
    assert!(!vehicle.composes(&VehiclePart::Cards.tag()));
    Ok(())
}

#[test]
fn an_open_projected_app_shows_in_the_open_apps_row_and_launches_again_without_asking() -> TestResult
{
    let mut vehicle = vehicle_projecting(vec![projected(transit(), "Transit", true)])?;
    vehicle.open_launcher()?;
    vehicle.tap(&vehicle.projected_entry(&transit())?)?;
    vehicle.open_transit_as_the_device_grants_it()?;

    vehicle.open_launcher()?;
    let switch = LauncherPart::OpenApp { last_used: 0 }.tag();
    assert_eq!(
        vehicle.accessible_name(&switch)?.as_deref(),
        Some("Transit")
    );
    vehicle.tap(&vehicle.projected_entry(&transit())?)?;

    assert!(vehicle.projected_opened.borrow().is_empty());
    assert!(vehicle.projected_page_shown()?);
    Ok(())
}

#[test]
fn the_launcher_button_leaves_the_projected_app_open_behind_home_and_back_closes_it() -> TestResult
{
    let mut vehicle = vehicle_projecting(vec![projected(transit(), "Transit", true)])?;
    vehicle.open_launcher()?;
    vehicle.tap(&vehicle.projected_entry(&transit())?)?;
    vehicle.open_transit_as_the_device_grants_it()?;

    vehicle.tap(&TaskbarPart::Launcher.tag())?;
    assert!(!vehicle.projected_page_shown()?);
    assert!(vehicle.composes(&VehiclePart::Cards.tag()));
    vehicle.open_launcher()?;
    vehicle.tap(&LauncherPart::OpenApp { last_used: 0 }.tag())?;
    assert!(vehicle.projected_page_shown()?);

    vehicle.tap(&TaskbarPart::Back.tag())?;
    assert_eq!(vehicle.hosted_frames()?, []);
    assert!(vehicle.composes(&VehiclePart::Cards.tag()));
    vehicle.open_launcher()?;
    assert!(!vehicle.composes(&LauncherPart::OpenApps.tag()));
    assert_eq!(vehicle.backs.take(), []);
    assert!(vehicle.projected_opened.borrow().is_empty());
    Ok(())
}

#[test]
fn the_long_press_menu_offers_home_only_to_apps_offering_it_and_close_once_open() -> TestResult {
    let mut transit_home = projected(transit(), "Transit", true);
    transit_home.offers_home = true;
    let mut vehicle = vehicle_projecting(vec![transit_home, projected(radar(), "Radar", true)])?;
    vehicle.open_launcher()?;

    vehicle.long_press(&vehicle.projected_entry(&radar())?)?;
    assert!(!vehicle.composes(&LauncherPart::Menu.tag()));
    vehicle.long_press(&vehicle.projected_entry(&transit())?)?;
    assert!(vehicle.composes(&menu_entry(MenuEntry::AddToHome)));
    assert!(!vehicle.composes(&menu_entry(MenuEntry::Close)));

    vehicle.screen.press_key(ShellKey::Back);
    vehicle.shown.come_to_rest(MOTION)?;
    vehicle.tap(&vehicle.projected_entry(&transit())?)?;
    vehicle.open_transit_as_the_device_grants_it()?;
    vehicle.open_launcher()?;
    vehicle.long_press(&vehicle.projected_entry(&transit())?)?;
    assert!(vehicle.composes(&menu_entry(MenuEntry::Close)));
    vehicle.tap(&menu_entry(MenuEntry::Close))?;

    assert!(!vehicle.projected_page_shown()?);
    assert!(!vehicle.composes(&LauncherPart::OpenApps.tag()));
    Ok(())
}
