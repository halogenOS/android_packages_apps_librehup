// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::Image;
use librehup_shell_model::{HomeApp, HomeAppsChange, HostedApp, ProviderId};
use librehup_vehicle_apps::DriverSide;

use super::{Listing, OpenAppByName, Shown, TestError, TestResult};
use crate::{
    LaunchTarget, LauncherAction, MenuEntry, Part, ProjectedApp, ProjectedApps, ProjectedPlace,
    ShellApp,
};

const MENU_ENTRIES: [MenuEntry; 3] = [
    MenuEntry::AddToHome,
    MenuEntry::RemoveFromHome,
    MenuEntry::Close,
];

fn transit() -> ProviderId {
    ProviderId::new("org.example.transit/org.example.transit.ProjectedApp")
}

fn radio() -> ProviderId {
    ProviderId::new("org.example.radio/org.example.radio.ProjectedApp")
}

fn maps() -> ProviderId {
    ProviderId::new("org.example.maps/org.example.maps.ProjectedApp")
}

fn projected(provider: ProviderId, label: &str, icon: Option<Image>) -> ProjectedApp {
    ProjectedApp {
        provider,
        label: label.to_owned(),
        icon,
        opens_full_screen: true,
        offers_home: false,
    }
}

fn three_projected(icon: Image) -> ProjectedApps {
    ProjectedApps::new(vec![
        projected(transit(), "Cc Transit", Some(icon)),
        ProjectedApp {
            opens_full_screen: false,
            ..projected(radio(), "Cc Radio", None)
        },
        ProjectedApp {
            offers_home: true,
            ..projected(maps(), "Zz Maps", None)
        },
    ])
}

fn place_of(apps: &ProjectedApps, provider: &ProviderId) -> Result<ProjectedPlace, TestError> {
    (apps.iter())
        .find(|(_, app)| app.provider == *provider)
        .map(|(place, _)| place)
        .ok_or(TestError::NotListed("a projected app"))
}

fn listing(projected_apps: ProjectedApps) -> Listing {
    Listing {
        projected_apps,
        ..Listing::new(DriverSide::Left)
    }
}

fn menu_entries(shown: &Shown) -> Vec<MenuEntry> {
    (MENU_ENTRIES.into_iter())
        .filter(|&entry| shown.composes(Part::MenuEntry(entry)))
        .collect()
}

fn home(provider: ProviderId) -> HomeApp {
    HomeApp::Hosted(hosted(provider))
}

fn hosted(provider: ProviderId) -> HostedApp {
    HostedApp::Projected(provider)
}

#[test]
fn projected_apps_that_open_full_screen_are_listed_by_name_among_the_apps() -> TestResult {
    let apps = three_projected(Image::encoded(Vec::<u8>::new(), 1, 1));
    let shown = Shown::showing(listing(apps.clone()))?;
    let transit = shown.bounds(Part::Projected(place_of(&apps, &transit())?))?;
    let beta = shown.bounds(Part::App(shown.ids[1].0))?;
    let delta = shown.bounds(Part::App(shown.ids[2].0))?;
    let (zeta, _) = shown.ids[shown.ids.len() - 1];
    let after_zeta = shown.bounds(Part::App(zeta))?;
    let maps = shown.bounds(Part::Projected(place_of(&apps, &maps())?))?;

    assert!(beta.y < transit.y && transit.y < delta.y);
    assert!(maps.x > after_zeta.x || maps.y > after_zeta.y);
    assert!(!shown.composes(Part::Projected(place_of(&apps, &radio())?)));
    Ok(())
}

#[test]
fn a_projected_app_is_named_and_shows_its_icon_in_its_entry() -> TestResult {
    let icon = Image::encoded(Vec::<u8>::new(), 1, 1);
    let apps = three_projected(icon.clone());
    let shown = Shown::showing(listing(apps.clone()))?;
    let entry = shown.bounds(Part::Projected(place_of(&apps, &transit())?))?;

    let pictured = (shown.screen.images().into_iter()).any(|(image, destination)| {
        image.id() == icon.id() && librehup_screens_test_support::encloses(entry, destination)
    });
    assert!(pictured);
    let nodes = shown.screen.view().accessibility().nodes.values();
    let named = (nodes.filter(|node| librehup_screens_test_support::encloses(entry, node.bounds)))
        .any(|node| node.name.as_deref() == Some("Cc Transit"));
    assert!(named);
    Ok(())
}

#[test]
fn a_tap_on_a_projected_app_launches_it() -> TestResult {
    let apps = three_projected(Image::encoded(Vec::<u8>::new(), 1, 1));
    let mut shown = Shown::showing(listing(apps.clone()))?;

    shown.tap(Part::Projected(place_of(&apps, &transit())?))?;

    assert_eq!(
        shown.taken_actions(),
        [LauncherAction::Launch(LaunchTarget::Projected(transit()))]
    );
    Ok(())
}

#[test]
fn a_projected_app_that_offers_home_can_be_added_to_home_and_removed_again() -> TestResult {
    let apps = three_projected(Image::encoded(Vec::<u8>::new(), 1, 1));
    let entry = Part::Projected(place_of(&apps, &maps())?);
    let mut shown = Shown::showing(listing(apps.clone()))?;

    shown.long_press(entry)?;
    assert_eq!(menu_entries(&shown), [MenuEntry::AddToHome]);
    shown.tap(Part::MenuEntry(MenuEntry::AddToHome))?;
    assert_eq!(
        shown.taken_actions(),
        [LauncherAction::ChangeHome(HomeAppsChange::Add(
            home(maps())
        ))]
    );

    let mut on_home = Shown::showing(Listing {
        home_apps: vec![home(maps())],
        ..listing(apps)
    })?;
    on_home.long_press(entry)?;
    assert_eq!(menu_entries(&on_home), [MenuEntry::RemoveFromHome]);
    Ok(())
}

#[test]
fn an_open_projected_app_offers_to_close_and_one_without_home_offers_nothing_more() -> TestResult {
    let apps = three_projected(Image::encoded(Vec::<u8>::new(), 1, 1));
    let entry = Part::Projected(place_of(&apps, &transit())?);
    let mut open = Shown::showing(Listing {
        open_apps: vec![OpenAppByName::Hosted(hosted(transit()))],
        ..listing(apps.clone())
    })?;

    open.long_press(entry)?;
    assert_eq!(menu_entries(&open), [MenuEntry::Close]);
    open.tap(Part::MenuEntry(MenuEntry::Close))?;
    assert_eq!(
        open.taken_actions(),
        [LauncherAction::CloseApp(ShellApp::Hosted(
            hosted(transit())
        ))]
    );

    let mut closed = Shown::showing(listing(apps))?;
    closed.long_press(entry)?;
    assert_eq!(menu_entries(&closed), []);
    assert!(!closed.composes(Part::Veil));
    assert_eq!(closed.taken_actions(), []);
    Ok(())
}
