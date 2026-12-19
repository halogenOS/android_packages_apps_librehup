// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::Rect;
use librehup_screens_controls::{HELD_PRESS_SCALE, STATE_CHANGE};
use librehup_screens_test_support::{encloses, icon_outlines, nearly_equal};
use librehup_shell_model::{ActivityName, HomeApp, HomeAppsChange, HostedApp, ProviderId};
use librehup_templated_apps::TemplatedAppId;
use librehup_vehicle_apps::DriverSide;

use super::{Listing, OpenAppByName, Shown, TestError, TestResult};
use crate::metrics::DISC;
use crate::{
    LaunchTarget, LaunchableActivities, LaunchableActivity, LaunchableTemplatedApp,
    LaunchableTemplatedApps, LauncherAction, MenuEntry, Part, ProjectedApp, ProjectedApps,
    TemplatedAppPlace,
};

fn nav_app() -> TemplatedAppId {
    TemplatedAppId::new("org.example.nav", "org.example.nav.NavCarAppService")
}

fn park_finder() -> TemplatedAppId {
    TemplatedAppId::new("org.example.parking", "org.example.parking.CarService")
}

fn two_templated_apps() -> LaunchableTemplatedApps {
    LaunchableTemplatedApps::new(vec![
        LaunchableTemplatedApp {
            id: nav_app(),
            label: "Cc Navigator".to_owned(),
            icon: None,
            can_be_home: true,
        },
        LaunchableTemplatedApp {
            id: park_finder(),
            label: "Zz ParkFinder".to_owned(),
            icon: None,
            can_be_home: false,
        },
    ])
}

fn place_of(
    apps: &LaunchableTemplatedApps,
    id: &TemplatedAppId,
) -> Result<TemplatedAppPlace, TestError> {
    (apps.iter())
        .find(|(_, app)| app.id == *id)
        .map(|(place, _)| place)
        .ok_or(TestError::NotListed("a templated app"))
}

fn listing(templated_apps: LaunchableTemplatedApps) -> Listing {
    Listing {
        templated_apps,
        ..Listing::new(DriverSide::Left)
    }
}

#[test]
fn templated_apps_are_listed_by_name_among_the_apps_and_a_tap_launches_one() -> TestResult {
    let apps = two_templated_apps();
    let mut shown = Shown::showing(listing(apps.clone()))?;
    let nav_entry = shown.bounds(Part::TemplatedApp(place_of(&apps, &nav_app())?))?;
    let beta = shown.bounds(Part::App(shown.ids[1].0))?;
    let delta = shown.bounds(Part::App(shown.ids[2].0))?;
    assert!(beta.y < nav_entry.y && nav_entry.y < delta.y);

    shown.tap(Part::TemplatedApp(place_of(&apps, &nav_app())?))?;
    assert_eq!(
        shown.taken_actions(),
        [LauncherAction::Launch(
            LaunchTarget::TemplatedApp(nav_app())
        )]
    );
    Ok(())
}

#[test]
fn only_a_templated_app_that_can_be_home_offers_to_join_home() -> TestResult {
    let apps = two_templated_apps();
    let mut shown = Shown::showing(listing(apps.clone()))?;
    shown.long_press(Part::TemplatedApp(place_of(&apps, &nav_app())?))?;
    assert!(shown.composes(Part::MenuEntry(MenuEntry::AddToHome)));
    shown.tap(Part::MenuEntry(MenuEntry::AddToHome))?;
    assert_eq!(
        shown.taken_actions(),
        [LauncherAction::ChangeHome(HomeAppsChange::Add(
            HomeApp::Hosted(HostedApp::TemplatedApp(nav_app()))
        ))]
    );

    let mut parking = Shown::showing(listing(apps.clone()))?;
    parking.long_press(Part::TemplatedApp(place_of(&apps, &park_finder())?))?;
    assert!(!parking.composes(Part::MenuEntry(MenuEntry::AddToHome)));
    Ok(())
}

fn accessible_name(shown: &Shown, part: Part) -> Result<Option<String>, TestError> {
    let bounds = shown.bounds(part)?;
    let nodes = shown.screen.view().accessibility().nodes.values();
    Ok((nodes.filter(|node| node.bounds == bounds)).find_map(|node| node.name.clone()))
}

fn disc_inside(shown: &Shown, container: Rect) -> Option<Rect> {
    shown
        .screen
        .fill_bounds_inside(container)
        .into_iter()
        .find(|fill| nearly_equal(fill.width, DISC) && nearly_equal(fill.height, DISC))
}

fn assert_top_right_badge(shown: &Shown, disc: Rect, badge: Rect) {
    assert!(encloses(disc, badge), "{badge:?} outside {disc:?}");
    assert!(
        nearly_equal(badge.x + badge.width, disc.x + disc.width),
        "badge right edge {badge:?} does not align with disc {disc:?}"
    );
    assert!(
        nearly_equal(badge.y, disc.y),
        "badge top edge {badge:?} does not align with disc {disc:?}"
    );
    assert!(
        badge.center().x > disc.center().x && badge.center().y < disc.center().y,
        "badge {badge:?} is not in the upper-right quadrant of {disc:?}"
    );
    assert!(
        shown.screen.path_bounds_inside(badge).is_some(),
        "no badge glyph drawn inside {badge:?}"
    );
    let colors = shown.theme.colors;
    let has_primary_fill = shown
        .screen
        .fills_at(badge.center())
        .into_iter()
        .any(|fill| fill.has_the_hue_of(colors.primary));
    assert!(has_primary_fill, "badge center missing primary fill");
    assert!(
        shown.screen.has_stroke_around(badge, colors.surface),
        "badge missing surface border stroke"
    );
}

#[test]
fn templated_apps_show_a_top_right_car_badge_while_regular_and_projected_apps_show_none()
-> TestResult {
    let car = lavashell_lucide::CAR_FRONT.icon()?;
    let apps = LaunchableTemplatedApps::new(vec![LaunchableTemplatedApp {
        id: nav_app(),
        label: "Navigator".to_owned(),
        icon: None,
        can_be_home: true,
    }]);
    let activities = LaunchableActivities::new(vec![LaunchableActivity {
        name: ActivityName::new("org.example.nav", "org.example.nav.MapActivity"),
        label: "Navigator".to_owned(),
        icon: None,
    }]);
    let projected_apps = ProjectedApps::new(vec![ProjectedApp {
        provider: ProviderId::new("org.example.transit/org.example.transit.ProjectedApp"),
        label: "Transit".to_owned(),
        icon: None,
        opens_full_screen: true,
        offers_home: false,
    }]);
    let shown = Shown::showing(Listing {
        activities: activities.clone(),
        projected_apps,
        templated_apps: apps.clone(),
        ..Listing::new(DriverSide::Left)
    })?;
    let place = place_of(&apps, &nav_app())?;
    let activity_place = activities
        .iter()
        .map(|(place, _)| place)
        .next()
        .ok_or(TestError::NotListed("Navigator activity"))?;
    let row = shown.bounds(Part::TemplatedApp(place))?;
    let badge = shown.bounds(Part::TemplatedAppBadge(place))?;
    let Some(disc) = disc_inside(&shown, row) else {
        panic!("disc missing from templated app row {row:?}");
    };

    assert!(encloses(row, badge));
    assert_top_right_badge(&shown, disc, badge);
    assert_eq!(shown.screen.drawn_icon_paths(car), icon_outlines(car));
    assert_eq!(
        accessible_name(&shown, Part::Activity(activity_place))?.as_deref(),
        Some("Navigator")
    );
    assert_eq!(
        accessible_name(&shown, Part::TemplatedApp(place))?.as_deref(),
        Some("Navigator, vehicle app")
    );
    Ok(())
}

#[test]
fn open_apps_and_long_press_menus_show_the_car_badge_only_for_templated_apps() -> TestResult {
    let car = lavashell_lucide::CAR_FRONT.icon()?;
    let single_outline = icon_outlines(car);
    let regular_nav = ActivityName::new("org.example.nav", "org.example.nav.MapActivity");
    let apps = LaunchableTemplatedApps::new(vec![LaunchableTemplatedApp {
        id: nav_app(),
        label: "Navigator".to_owned(),
        icon: None,
        can_be_home: true,
    }]);
    let activities = LaunchableActivities::new(vec![LaunchableActivity {
        name: regular_nav.clone(),
        label: "Navigator".to_owned(),
        icon: None,
    }]);
    let mut shown = Shown::showing(Listing {
        activities: activities.clone(),
        templated_apps: apps.clone(),
        open_apps: vec![
            OpenAppByName::Hosted(HostedApp::TemplatedApp(nav_app())),
            OpenAppByName::Hosted(HostedApp::Activity(regular_nav)),
            OpenAppByName::Included("Alpha"),
        ],
        ..Listing::new(DriverSide::Left)
    })?;
    let templated_place = place_of(&apps, &nav_app())?;
    let activity_place = activities
        .iter()
        .map(|(place, _)| place)
        .next()
        .ok_or(TestError::NotListed("Navigator"))?;

    assert!(shown.composes(Part::OpenAppBadge { last_used: 0 }));
    assert!(!shown.composes(Part::OpenAppBadge { last_used: 1 }));
    assert!(!shown.composes(Part::OpenAppBadge { last_used: 2 }));
    assert_eq!(
        accessible_name(&shown, Part::OpenApp { last_used: 0 })?.as_deref(),
        Some("Navigator, vehicle app")
    );
    assert_eq!(
        accessible_name(&shown, Part::CloseOpenApp { last_used: 0 })?.as_deref(),
        Some("Close Navigator, vehicle app")
    );
    assert_eq!(
        accessible_name(&shown, Part::OpenApp { last_used: 1 })?.as_deref(),
        Some("Navigator")
    );
    assert_eq!(
        accessible_name(&shown, Part::CloseOpenApp { last_used: 1 })?.as_deref(),
        Some("Close Navigator")
    );

    let open_slot = shown.bounds(Part::OpenApp { last_used: 0 })?;
    let open_badge = shown.bounds(Part::OpenAppBadge { last_used: 0 })?;
    let Some(open_disc) = disc_inside(&shown, open_slot) else {
        panic!("disc missing from open templated app slot {open_slot:?}");
    };
    assert_top_right_badge(&shown, open_disc, open_badge);
    assert_eq!(
        shown.screen.drawn_icon_paths(car).len(),
        single_outline.len() * 2
    );

    shown.long_press(Part::TemplatedApp(templated_place))?;
    assert!(shown.composes(Part::MenuBadge));
    let board_menu_badge = shown.bounds(Part::MenuBadge)?;
    assert!(shown.screen.path_bounds_inside(board_menu_badge).is_some());
    assert_eq!(
        shown.screen.drawn_icon_paths(car).len(),
        single_outline.len() * 3
    );
    shown.tap(Part::Veil)?;
    assert!(!shown.composes(Part::MenuBadge));

    shown.long_press(Part::OpenApp { last_used: 0 })?;
    assert!(shown.composes(Part::MenuBadge));
    let open_menu_badge = shown.bounds(Part::MenuBadge)?;
    assert!(shown.screen.path_bounds_inside(open_menu_badge).is_some());
    shown.tap(Part::Veil)?;

    shown.long_press(Part::Activity(activity_place))?;
    assert!(shown.composes(Part::Menu));
    assert!(!shown.composes(Part::MenuBadge));
    shown.tap(Part::Veil)?;

    shown.long_press(Part::OpenApp { last_used: 1 })?;
    assert!(shown.composes(Part::Menu));
    assert!(!shown.composes(Part::MenuBadge));
    Ok(())
}

#[test]
fn a_templated_app_badge_scales_with_its_disc_while_held() -> TestResult {
    let apps = two_templated_apps();
    let mut shown = Shown::showing(listing(apps.clone()))?;
    let place = place_of(&apps, &nav_app())?;
    let colors = shown.theme.colors;
    let row = shown.bounds(Part::TemplatedApp(place))?;
    let resting_badge = shown.bounds(Part::TemplatedAppBadge(place))?;
    let Some(resting_disc) = disc_inside(&shown, row) else {
        panic!("disc missing from templated app row {row:?}");
    };
    let Some(resting_glyph) = shown.screen.path_bounds_inside(resting_badge) else {
        panic!("badge glyph missing at rest inside {resting_badge:?}");
    };

    shown.screen.touch_down(&Part::TemplatedApp(place).tag())?;
    shown.screen.advance(STATE_CHANGE)?;
    let pressed_fills = shown.screen.fills_inside(row);
    let Some(pressed_disc) = pressed_fills
        .iter()
        .find(|fill| fill.color == colors.app_disc)
        .map(|fill| fill.outline.rect)
    else {
        panic!("disc fill missing while pressed inside {row:?}");
    };
    let Some(pressed_badge) = pressed_fills
        .iter()
        .find(|fill| fill.color == colors.primary)
        .map(|fill| fill.outline.rect)
    else {
        panic!("badge fill missing while pressed inside {row:?}");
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

    shown.screen.touch_up(&Part::TemplatedApp(place).tag())?;
    shown.screen.settle(STATE_CHANGE)?;
    assert!(
        shown
            .screen
            .has_stroke_around(resting_badge, colors.surface)
    );
    Ok(())
}
