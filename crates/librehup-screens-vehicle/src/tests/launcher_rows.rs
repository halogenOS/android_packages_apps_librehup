// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_projection_api::ShellKey;
use librehup_screens_launcher::{
    LaunchableActivity, MenuEntry, Part as LauncherPart, ProjectedApp,
};
use librehup_settings_core::{DisplayChoice, DisplaySettings, DriverSide};
use librehup_shell_model::{
    HomeApp, HomeApps, HomeAppsChange, HostedApp, PageNumber, ProviderId, ShellWindow, WindowError,
    WindowRequest,
};

use super::hosted_activities::{gallery, gallery_page};
use super::hosted_windows::bottom_bar_on_the_left;
use super::{
    Listed, MOTION, TestError, TestResult, Vehicle, WIDE, hosted_change, menu_entry,
    nothing_on_home,
};
use crate::{ShellApp, VehiclePart};

fn activity() -> HostedApp {
    HostedApp::Activity(gallery())
}

fn vehicle_listing_gallery(display: DisplaySettings) -> Result<Vehicle, TestError> {
    let listed = Listed {
        apps: Vec::new(),
        activities: vec![LaunchableActivity {
            name: gallery(),
            label: "Gallery".to_owned(),
            icon: None,
        }],
        cards_on_home: nothing_on_home(),
        home_apps: HomeApps::new(),
    };
    let mut vehicle = Vehicle::listing(WIDE, display, listed)?;
    vehicle.settle()?;
    Ok(vehicle)
}

impl Vehicle {
    fn gallery_entry(&self) -> Result<String, TestError> {
        let place = (self.screen.screens.activities.iter())
            .find(|(_, listed)| listed.name == gallery())
            .map(|(place, _)| place)
            .ok_or_else(|| TestError::NotListed(gallery().to_string()))?;
        Ok(LauncherPart::Activity(place).tag())
    }

    fn home_windows_shown(&mut self) -> Result<Vec<ShellWindow<HostedApp>>, TestError> {
        let frames = self.hosted_frames()?;
        Ok((frames.into_iter())
            .filter(|frame| frame.shown && matches!(frame.window, ShellWindow::Home(_)))
            .map(|frame| frame.window)
            .collect())
    }

    fn pages_shown(&mut self) -> Result<Vec<ShellWindow<HostedApp>>, TestError> {
        let frames = self.hosted_frames()?;
        Ok((frames.into_iter())
            .filter(|frame| frame.shown && matches!(frame.window, ShellWindow::Page { .. }))
            .map(|frame| frame.window)
            .collect())
    }

    fn apply(&mut self, requests: Vec<WindowRequest<ProviderId>>) -> TestResult {
        let refused = self.screen.apply_window_requests(requests);
        assert_eq!(refused, Vec::<WindowError<ShellApp>>::new());
        self.settle()
    }

    fn open_apps_shown(&self) -> usize {
        let open =
            (self.screen.inputs.windows).peek_with(|windows| windows.stacks_from_bottom().len());
        (0..open)
            .filter(|&last_used| self.composes(&LauncherPart::OpenApp { last_used }.tag()))
            .count()
    }
}

#[test]
fn an_activity_added_to_home_from_its_long_press_shows_behind_the_cards() -> TestResult {
    let mut vehicle = vehicle_listing_gallery(bottom_bar_on_the_left())?;
    vehicle.open_launcher()?;

    vehicle.long_press(&vehicle.gallery_entry()?)?;
    assert!(!vehicle.composes(&menu_entry(MenuEntry::RemoveFromHome)));
    vehicle.tap(&menu_entry(MenuEntry::AddToHome))?;
    vehicle.settle()?;

    assert_eq!(
        vehicle.home_apps.with(|apps| apps.listed().to_vec()),
        [HomeApp::Hosted(activity())]
    );
    let kept = vehicle.kept_home_apps.borrow().last().cloned();
    assert_eq!(
        kept.map(|apps| apps.listed().to_vec()),
        Some(vec![HomeApp::Hosted(activity())])
    );
    assert!(vehicle.composes(&LauncherPart::Card.tag()));
    assert!(!vehicle.composes(&LauncherPart::Menu.tag()));
    vehicle.screen.press_key(ShellKey::Back);
    vehicle.settle()?;
    assert_eq!(
        vehicle.home_windows_shown()?,
        [ShellWindow::Home(activity())]
    );
    assert!(vehicle.bounds(&VehiclePart::Cards.tag())?.width < WIDE.content()?.width);
    Ok(())
}

#[test]
fn a_home_activity_removed_from_home_from_its_long_press_leaves_home_to_the_cards() -> TestResult {
    let mut vehicle = vehicle_listing_gallery(bottom_bar_on_the_left())?;
    vehicle
        .home_apps
        .change(hosted_change(HomeAppsChange::Select(activity())));
    vehicle.settle()?;
    assert_eq!(
        vehicle.home_windows_shown()?,
        [ShellWindow::Home(activity())]
    );
    vehicle.open_launcher()?;

    vehicle.long_press(&vehicle.gallery_entry()?)?;
    assert!(!vehicle.composes(&menu_entry(MenuEntry::AddToHome)));
    vehicle.tap(&menu_entry(MenuEntry::RemoveFromHome))?;
    vehicle.settle()?;
    vehicle.screen.press_key(ShellKey::Back);
    vehicle.settle()?;

    vehicle.home_apps.with(|apps| {
        assert_eq!(apps.listed(), []);
        assert_eq!(apps.removed(), [HomeApp::Hosted(activity())]);
    });
    assert_eq!(vehicle.home_windows_shown()?, []);
    assert_eq!(
        vehicle.bounds(&VehiclePart::Cards.tag())?.width,
        WIDE.content()?.width
    );
    Ok(())
}

#[test]
fn an_open_activity_closes_from_its_long_press() -> TestResult {
    let mut vehicle = vehicle_listing_gallery(bottom_bar_on_the_left())?;
    vehicle.launch(&gallery())?;
    vehicle.open_launcher()?;

    vehicle.long_press(&vehicle.gallery_entry()?)?;
    vehicle.tap(&menu_entry(MenuEntry::Close))?;

    assert_eq!(vehicle.hosted_frames()?, []);
    assert_eq!(vehicle.open_apps_shown(), 0);
    assert!(!vehicle.composes(&LauncherPart::OpenApps.tag()));
    Ok(())
}

#[test]
fn the_open_apps_row_switches_to_an_open_app_closes_them_and_leaves_with_the_last() -> TestResult {
    let right_hand = bottom_bar_on_the_left().with(DisplayChoice::DriverSide(DriverSide::Right));
    for display in [bottom_bar_on_the_left(), right_hand] {
        let mut vehicle = vehicle_listing_gallery(display)?;
        vehicle.open_launcher()?;
        assert!(!vehicle.composes(&LauncherPart::OpenApps.tag()));
        vehicle.screen.press_key(ShellKey::Back);
        vehicle.settle()?;
        vehicle.launch(&gallery())?;
        vehicle.open_settings()?;
        vehicle.open_launcher()?;
        assert_eq!(vehicle.open_apps_shown(), 2);

        vehicle.tap(&LauncherPart::OpenApp { last_used: 1 }.tag())?;
        assert!(!vehicle.composes(&LauncherPart::Card.tag()));
        assert_eq!(vehicle.pages_shown()?, [gallery_page()]);

        vehicle.open_launcher()?;
        vehicle.tap(&LauncherPart::CloseOpenApp { last_used: 0 }.tag())?;
        assert_eq!(vehicle.hosted_frames()?, []);
        assert_eq!(vehicle.open_apps_shown(), 1);
        vehicle.tap(&LauncherPart::OpenApp { last_used: 0 }.tag())?;
        assert!(vehicle.composes(&VehiclePart::Page.tag()));

        vehicle.open_launcher()?;
        vehicle.tap(&LauncherPart::CloseOpenApp { last_used: 0 }.tag())?;
        assert!(!vehicle.composes(&LauncherPart::OpenApps.tag()));
        assert!(vehicle.composes(&LauncherPart::Card.tag()));
        vehicle.screen.press_key(ShellKey::Back);
        vehicle.settle()?;
        assert!(!vehicle.composes(&VehiclePart::Page.tag()));
    }
    Ok(())
}

#[test]
fn back_closes_only_the_long_press_menu_and_the_next_back_leaves_the_launcher() -> TestResult {
    let mut vehicle = vehicle_listing_gallery(bottom_bar_on_the_left())?;
    vehicle.open_launcher()?;
    vehicle.long_press(&vehicle.gallery_entry()?)?;
    assert!(vehicle.composes(&LauncherPart::Menu.tag()));

    vehicle.screen.press_key(ShellKey::Back);
    vehicle.shown.come_to_rest(MOTION)?;
    assert!(!vehicle.composes(&LauncherPart::Menu.tag()));
    assert!(vehicle.composes(&LauncherPart::Card.tag()));

    vehicle.screen.press_key(ShellKey::Back);
    vehicle.settle()?;
    assert!(!vehicle.composes(&LauncherPart::Card.tag()));
    Ok(())
}

#[test]
fn a_menu_open_when_the_launcher_hides_is_gone_when_the_launcher_shows_again() -> TestResult {
    let mut vehicle = vehicle_listing_gallery(bottom_bar_on_the_left())?;
    vehicle.open_launcher()?;
    vehicle.long_press(&vehicle.gallery_entry()?)?;

    vehicle.apply(vec![WindowRequest::HideLauncher])?;
    assert!(!vehicle.composes(&LauncherPart::Card.tag()));
    vehicle.open_launcher()?;

    assert!(vehicle.composes(&LauncherPart::Card.tag()));
    assert!(!vehicle.composes(&LauncherPart::Menu.tag()));
    vehicle.screen.press_key(ShellKey::Back);
    vehicle.settle()?;
    assert!(!vehicle.composes(&LauncherPart::Card.tag()));
    Ok(())
}

#[test]
fn an_open_projected_app_is_named_in_the_open_apps_row_as_the_device_names_it() -> TestResult {
    let transit = ProviderId::new("org.example.transit/org.example.transit.ProjectedApp");
    let mut vehicle = vehicle_listing_gallery(bottom_bar_on_the_left())?;
    vehicle.screen.set_projected_apps(vec![ProjectedApp {
        provider: transit.clone(),
        label: "Transit".to_owned(),
        icon: None,
        opens_full_screen: true,
        offers_home: false,
    }]);
    vehicle.apply(vec![WindowRequest::OpenApp {
        app: transit,
        first_page: PageNumber::new(1),
    }])?;
    vehicle.open_launcher()?;

    let switch = LauncherPart::OpenApp { last_used: 0 }.tag();
    let close = LauncherPart::CloseOpenApp { last_used: 0 }.tag();
    assert_eq!(
        vehicle.accessible_name(&switch)?.as_deref(),
        Some("Transit")
    );
    assert_eq!(
        vehicle.accessible_name(&close)?.as_deref(),
        Some("Close Transit")
    );
    Ok(())
}
