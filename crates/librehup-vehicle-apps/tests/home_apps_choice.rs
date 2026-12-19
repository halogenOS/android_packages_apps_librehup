// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::cell::RefCell;
use std::rc::Rc;

use librehup_shell_model::{HomeApp, HomeApps, HomeAppsChange, HostedApp, ProviderId};
use librehup_vehicle_apps::HomeAppsChoice;

fn maps() -> HomeApp {
    HomeApp::Hosted(HostedApp::Projected(ProviderId::new(
        "org.example.maps/.Maps",
    )))
}

fn kept_choice() -> (HomeAppsChoice, Rc<RefCell<Vec<HomeApps<HomeApp>>>>) {
    let kept: Rc<RefCell<Vec<HomeApps<HomeApp>>>> = Rc::default();
    let keeping = Rc::clone(&kept);
    let choice = HomeAppsChoice::new(HomeApps::new(), move |apps| {
        keeping.borrow_mut().push(apps.clone());
    });
    (choice, kept)
}

#[test]
fn a_change_is_kept_and_shown_once_and_a_change_that_changes_nothing_is_not_kept() {
    let (choice, kept) = kept_choice();

    choice.change(HomeAppsChange::Select(maps()));
    choice.change(HomeAppsChange::Select(maps()));
    choice.change(HomeAppsChange::Add(maps()));

    assert_eq!(choice.with(|apps| apps.active().cloned()), Some(maps()));
    let kept = kept.borrow();
    let [only] = kept.as_slice() else {
        panic!("one change is kept: {kept:?}");
    };
    assert_eq!(only.listed(), [maps()]);
}
