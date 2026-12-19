// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_hosted_windows::WindowRole;
use librehup_projection_api::ShellKey;
use librehup_screens_launcher::{LaunchableActivity, Part as LauncherPart};
use librehup_settings_core::{
    AppAccess, AppAccessKey, AppAccessPolicy, DisplayChoice, DisplaySettings, TaskbarEdge,
};
use librehup_shell_insets::PixelInsets;
use librehup_shell_model::{ActivityName, HomeApps, HostedApp, PageNumber, ShellWindow};

use super::{Listed, TestError, TestResult, Vehicle, WIDE, nothing_on_home};
use crate::HostedWindowFrame;

pub(super) fn gallery() -> ActivityName {
    ActivityName::new("org.example.gallery", "org.example.gallery.Gallery")
}

pub(super) fn gallery_page() -> ShellWindow<HostedApp> {
    ShellWindow::Page {
        app: HostedApp::Activity(gallery()),
        page: PageNumber::new(0),
    }
}

pub(super) fn vehicle_listing_gallery_with(display: DisplaySettings) -> Result<Vehicle, TestError> {
    let listed = LaunchableActivity {
        name: gallery(),
        label: "Gallery".to_owned(),
        icon: None,
    };
    let listed = Listed {
        apps: Vec::new(),
        activities: vec![listed],
        cards_on_home: nothing_on_home(),
        home_apps: HomeApps::new(),
    };
    Vehicle::listing(WIDE, display, listed)
}

pub(super) fn vehicle_listing_gallery() -> Result<Vehicle, TestError> {
    let bottom_bar =
        DisplaySettings::default().with(DisplayChoice::TaskbarEdge(TaskbarEdge::Bottom));
    vehicle_listing_gallery_with(bottom_bar)
}

impl Vehicle {
    pub(super) fn launch(&mut self, activity: &ActivityName) -> TestResult {
        self.open_launcher()?;
        let place = (self.screen.screens.activities.iter())
            .find(|(_, listed)| listed.name == *activity)
            .map(|(place, _)| place)
            .ok_or_else(|| TestError::NotListed(activity.to_string()))?;
        self.tap(&LauncherPart::Activity(place).tag())
    }

    pub(super) fn hosted_frames(&mut self) -> Result<Vec<HostedWindowFrame>, TestError> {
        Ok(self.window_frames.frames_in(self.shown.view())?)
    }
}

#[test]
fn a_launched_activity_spans_the_shown_screen_and_keeps_its_content_off_the_taskbar() -> TestResult
{
    let mut vehicle = vehicle_listing_gallery()?;

    vehicle.launch(&gallery())?;

    let frames = vehicle.hosted_frames()?;
    let [frame] = frames.as_slice() else {
        panic!("one window is hosted: {frames:?}");
    };
    assert_eq!(frame.window, gallery_page());
    assert_eq!(frame.role, WindowRole::App(None));
    assert!(frame.shown);
    let pixels = frame.frame.pixels;
    assert_eq!(
        (pixels.width, pixels.height),
        (WIDE.shown.width, WIDE.shown.height)
    );
    let PixelInsets {
        left,
        top,
        right,
        bottom,
    } = frame.insets.visible;
    assert_eq!((left, top, right), (0, 0, 0));
    assert!(bottom > 0 && bottom < pixels.height, "{bottom}");
    Ok(())
}

#[test]
fn back_reaches_a_launched_activity_and_its_end_closes_its_window() -> TestResult {
    let mut vehicle = vehicle_listing_gallery()?;
    vehicle.launch(&gallery())?;

    vehicle.screen.press_key(ShellKey::Back);
    vehicle.settle()?;

    assert_eq!(vehicle.backs.take(), [gallery_page()]);
    assert_eq!(vehicle.hosted_frames()?.len(), 1);
    vehicle.screen.end_activity(gallery())?;
    vehicle.settle()?;
    assert_eq!(vehicle.hosted_frames()?, []);
    Ok(())
}

fn maps() -> ActivityName {
    ActivityName::new("org.example.maps", "org.example.maps.Maps")
}

fn vehicle_listing_gallery_and_maps() -> Result<Vehicle, TestError> {
    let bottom_bar =
        DisplaySettings::default().with(DisplayChoice::TaskbarEdge(TaskbarEdge::Bottom));
    let listed = Listed {
        apps: Vec::new(),
        activities: vec![
            LaunchableActivity {
                name: gallery(),
                label: "Gallery".to_owned(),
                icon: None,
            },
            LaunchableActivity {
                name: maps(),
                label: "Maps".to_owned(),
                icon: None,
            },
        ],
        cards_on_home: nothing_on_home(),
        home_apps: HomeApps::new(),
    };
    Vehicle::listing(WIDE, bottom_bar, listed)
}

#[test]
fn activity_ended_then_foregrounded_returns_the_app_to_the_foreground() -> TestResult {
    let mut vehicle = vehicle_listing_gallery()?;
    vehicle.launch(&gallery())?;
    assert_eq!(vehicle.hosted_frames()?.len(), 1);

    vehicle.screen.end_activity(gallery())?;
    vehicle.settle()?;
    assert_eq!(vehicle.hosted_frames()?, []);

    vehicle
        .screen
        .activity_foregrounded(gallery(), gallery().package());
    vehicle.settle()?;
    let frames = vehicle.hosted_frames()?;
    let [frame] = frames.as_slice() else {
        panic!("one foregrounded window is hosted: {frames:?}");
    };
    assert_eq!(frame.window, gallery_page());
    assert!(frame.shown);
    assert_eq!(vehicle.discarded_parked_activities.take(), []);
    Ok(())
}

#[test]
fn activity_foregrounded_is_ignored_after_app_is_locked_via_app_access() -> TestResult {
    let mut vehicle = vehicle_listing_gallery()?;
    vehicle.launch(&gallery())?;
    vehicle.screen.end_activity(gallery())?;
    vehicle.settle()?;
    assert_eq!(vehicle.hosted_frames()?, []);

    vehicle.screen.set_app_access(AppAccessPolicy::new().with(
        AppAccessKey::package(gallery().package()),
        AppAccess::Locked,
    ));
    vehicle.settle()?;
    assert_eq!(vehicle.discarded_parked_activities.take(), [gallery()]);

    vehicle
        .screen
        .activity_foregrounded(gallery(), gallery().package());
    vehicle.settle()?;
    assert_eq!(vehicle.hosted_frames()?, []);
    Ok(())
}

#[test]
fn activity_foregrounded_blocks_cross_package_launch_into_locked_or_hidden_package() -> TestResult {
    for restricted in [AppAccess::Locked, AppAccess::Hidden] {
        let mut vehicle = vehicle_listing_gallery_and_maps()?;
        vehicle.screen.set_app_access(
            AppAccessPolicy::new().with(AppAccessKey::package(maps().package()), restricted),
        );
        vehicle.launch(&gallery())?;
        vehicle.screen.end_activity(gallery())?;
        vehicle.settle()?;
        assert_eq!(vehicle.hosted_frames()?, []);

        vehicle
            .screen
            .activity_foregrounded(gallery(), maps().package());
        vehicle.settle()?;
        assert_eq!(vehicle.hosted_frames()?, []);
        assert_eq!(vehicle.discarded_parked_activities.take(), [gallery()]);
    }
    Ok(())
}

#[test]
fn activity_foregrounded_is_ignored_after_switching_to_another_app() -> TestResult {
    let mut vehicle = vehicle_listing_gallery_and_maps()?;
    vehicle.launch(&gallery())?;
    vehicle.screen.end_activity(gallery())?;
    vehicle.settle()?;
    assert_eq!(vehicle.hosted_frames()?, []);

    vehicle.launch(&maps())?;
    assert_eq!(vehicle.discarded_parked_activities.take(), [gallery()]);

    vehicle
        .screen
        .activity_foregrounded(gallery(), gallery().package());
    vehicle.settle()?;
    let frames = vehicle.hosted_frames()?;
    let [frame] = frames.as_slice() else {
        panic!("only the active app should remain hosted: {frames:?}");
    };
    assert_eq!(
        frame.window,
        ShellWindow::Page {
            app: HostedApp::Activity(maps()),
            page: PageNumber::new(0),
        }
    );
    Ok(())
}

#[test]
fn activity_foregrounded_is_ignored_while_session_locked_unlock_open_or_hidden() -> TestResult {
    let mut vehicle = vehicle_listing_gallery()?;
    vehicle.launch(&gallery())?;
    vehicle.screen.end_activity(gallery())?;
    vehicle.settle()?;
    assert_eq!(vehicle.hosted_frames()?, []);

    vehicle.screen.set_session_locked(true);
    vehicle.settle()?;
    assert_eq!(vehicle.discarded_parked_activities.take(), [gallery()]);
    vehicle
        .screen
        .activity_foregrounded(gallery(), gallery().package());
    vehicle.settle()?;
    assert_eq!(vehicle.hosted_frames()?, []);

    vehicle.screen.set_session_locked(false);
    vehicle.settle()?;
    vehicle.launch(&gallery())?;
    vehicle.screen.end_activity(gallery())?;
    vehicle.settle()?;
    vehicle.screen.set_app_access(AppAccessPolicy::new().with(
        AppAccessKey::package(gallery().package()),
        AppAccess::Hidden,
    ));
    vehicle.settle()?;
    assert_eq!(vehicle.discarded_parked_activities.take(), [gallery()]);
    vehicle
        .screen
        .activity_foregrounded(gallery(), gallery().package());
    vehicle.settle()?;
    assert_eq!(vehicle.hosted_frames()?, []);

    let mut vehicle = vehicle_listing_gallery_and_maps()?;
    let locked_provider = librehup_shell_model::ProviderId::new("org.example.maps/.Projected");
    vehicle.screen.set_app_access(AppAccessPolicy::new().with(
        AppAccessKey::provider(locked_provider.clone()),
        AppAccess::Locked,
    ));
    vehicle.launch(&gallery())?;
    vehicle.screen.open_projected_app(locked_provider);
    vehicle.settle()?;
    assert!(vehicle.screen.inputs.unlock.is_open());
    vehicle.screen.end_activity(gallery())?;
    vehicle.settle()?;
    vehicle
        .screen
        .activity_foregrounded(gallery(), gallery().package());
    vehicle.settle()?;
    assert_eq!(vehicle.discarded_parked_activities.take(), [gallery()]);
    assert_eq!(vehicle.hosted_frames()?, []);
    Ok(())
}
