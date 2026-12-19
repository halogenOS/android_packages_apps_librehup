// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only

use librehup_shell_model::{HomeApps, HomeAppsChange, RememberedHomeApps};

type App = &'static str;

const MAPS: App = "maps";
const TRANSIT: App = "transit";
const FERRY: App = "ferry";

fn everything(_: &App) -> bool {
    true
}

fn listing(apps: &[App]) -> HomeApps<App> {
    let mut home = HomeApps::new();
    for app in apps {
        assert!(home.apply(HomeAppsChange::Add(*app)));
    }
    home
}

#[test]
fn an_added_app_is_listed_once_after_the_others_and_home_holds_the_first() {
    let mut home = listing(&[MAPS, TRANSIT]);

    assert!(!home.apply(HomeAppsChange::Add(MAPS)));

    assert_eq!(home.listed(), [MAPS, TRANSIT]);
    assert_eq!(home.active(), None);
    assert_eq!(home.shown(everything), Some(&MAPS));
}

#[test]
fn a_selected_app_joins_the_list_once_and_home_holds_it() {
    let mut home = listing(&[MAPS]);

    assert!(home.apply(HomeAppsChange::Select(TRANSIT)));
    assert!(!home.apply(HomeAppsChange::Select(TRANSIT)));

    assert_eq!(home.listed(), [MAPS, TRANSIT]);
    assert_eq!(home.active(), Some(&TRANSIT));
    assert_eq!(home.shown(everything), Some(&TRANSIT));
}

#[test]
fn hidden_home_holds_nothing_and_shows_the_active_app_again() {
    let mut home = listing(&[MAPS, TRANSIT]);
    assert!(home.apply(HomeAppsChange::Select(TRANSIT)));

    assert!(home.apply(HomeAppsChange::Hide));
    assert!(!home.apply(HomeAppsChange::Hide));
    assert!(home.is_hidden());
    assert_eq!(home.shown(everything), None);
    assert_eq!(home.active(), Some(&TRANSIT));

    assert!(home.apply(HomeAppsChange::ToggleHidden));
    assert_eq!(home.shown(everything), Some(&TRANSIT));
    assert!(home.apply(HomeAppsChange::ToggleHidden));
    assert!(home.apply(HomeAppsChange::Show));
    assert_eq!(home.shown(everything), Some(&TRANSIT));
}

#[test]
fn selecting_an_app_shows_hidden_home_with_it() {
    let mut home = listing(&[MAPS, TRANSIT]);
    assert!(home.apply(HomeAppsChange::Hide));

    assert!(home.apply(HomeAppsChange::Select(MAPS)));

    assert!(!home.is_hidden());
    assert_eq!(home.shown(everything), Some(&MAPS));
}

#[test]
fn removing_the_active_app_makes_home_hold_the_first_app_left() {
    let mut home = listing(&[MAPS, TRANSIT, FERRY]);
    assert!(home.apply(HomeAppsChange::Select(FERRY)));

    assert!(home.apply(HomeAppsChange::Remove(FERRY)));

    assert_eq!(home.listed(), [MAPS, TRANSIT]);
    assert_eq!(home.active(), Some(&MAPS));
    assert_eq!(home.removed(), [FERRY]);
}

#[test]
fn removing_the_last_app_leaves_home_with_only_the_cards() {
    let mut home = listing(&[MAPS]);
    assert!(home.apply(HomeAppsChange::Select(MAPS)));

    assert!(home.apply(HomeAppsChange::Remove(MAPS)));
    assert!(!home.apply(HomeAppsChange::Remove(MAPS)));

    assert_eq!(home.listed(), Vec::<App>::new());
    assert_eq!(home.active(), None);
    assert_eq!(home.shown(everything), None);
}

#[test]
fn removing_another_app_keeps_the_active_app() {
    let mut home = listing(&[MAPS, TRANSIT]);
    assert!(home.apply(HomeAppsChange::Select(TRANSIT)));

    assert!(home.apply(HomeAppsChange::Remove(MAPS)));

    assert_eq!(home.active(), Some(&TRANSIT));
}

#[test]
fn removing_an_app_records_it_as_removed_until_it_is_added_again() {
    let mut home = listing(&[MAPS, TRANSIT]);

    assert!(home.apply(HomeAppsChange::Remove(TRANSIT)));
    assert_eq!(home.listed(), [MAPS]);
    assert_eq!(home.removed(), [TRANSIT]);

    assert!(home.apply(HomeAppsChange::Add(TRANSIT)));
    assert_eq!(home.removed(), Vec::<App>::new());
    assert_eq!(home.listed(), [MAPS, TRANSIT]);
}

#[test]
fn an_unavailable_active_app_stays_remembered_while_home_holds_the_first_available_one() {
    let mut home = listing(&[MAPS, TRANSIT, FERRY]);
    assert!(home.apply(HomeAppsChange::Select(FERRY)));

    let without_ferry_and_maps = |app: &App| ![FERRY, MAPS].contains(app);
    assert_eq!(home.shown(without_ferry_and_maps), Some(&TRANSIT));
    assert_eq!(home.listed(), [MAPS, TRANSIT, FERRY]);
    assert_eq!(home.active(), Some(&FERRY));
    assert_eq!(home.shown(everything), Some(&FERRY));
    assert_eq!(home.shown(|_| false), None);
}

#[test]
fn restored_apps_count_once_and_an_active_app_that_is_not_listed_is_dropped() {
    let restored = HomeApps::restored(RememberedHomeApps {
        listed: vec![MAPS, TRANSIT, MAPS],
        removed: vec![FERRY, TRANSIT, FERRY],
        active: Some(FERRY),
        hidden: true,
    });

    assert_eq!(restored.listed(), [MAPS, TRANSIT]);
    assert_eq!(restored.removed(), [FERRY]);
    assert_eq!(restored.active(), None);
    assert!(restored.is_hidden());
}
