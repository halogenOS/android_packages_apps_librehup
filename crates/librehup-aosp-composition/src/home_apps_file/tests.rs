// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::fs;
use std::sync::mpsc::Receiver;

use librehup_shell_model::{
    ActivityName, HomeApp, HomeApps, HomeAppsChange, HostedApp, IncludedAppKey, ProviderId,
};
use librehup_vehicle_apps::HomeAppsChoice;

use super::{HomeAppsFailure, HomeAppsFile, HomeAppsSaver, LoadedHomeApps, home_apps_choice};
use crate::file_keeper::FileKeeper;
use crate::file_keeper::tests::reported;
use crate::private_file::PrivateFile;
use crate::private_file::tests::{scratch_directory, scratch_file};

fn maps() -> HomeApp {
    HomeApp::Hosted(HostedApp::Projected(ProviderId::new(
        "org.example.maps/org.example.maps.Home",
    )))
}

fn transit() -> HomeApp {
    HomeApp::Hosted(HostedApp::Projected(ProviderId::new(
        "org.example.transit/org.example.transit.Home",
    )))
}

fn charging() -> HomeApp {
    HomeApp::Hosted(HostedApp::Activity(ActivityName::new(
        "org.example.charging",
        "org.example.charging.Main",
    )))
}

fn vitals() -> HomeApp {
    HomeApp::Included(IncludedAppKey::new("vehicle-vitals"))
}

struct Session {
    keeper: FileKeeper<HomeAppsSaver>,
    choice: HomeAppsChoice,
    load_failures: Vec<HomeAppsFailure>,
    save_failures: Receiver<HomeAppsFailure>,
}

impl Session {
    fn next_screen(&self) -> HomeAppsChoice {
        home_apps_choice(self.keeper.kept())
    }

    fn ended(self) -> Vec<HomeAppsFailure> {
        drop(self.keeper);
        self.save_failures.iter().collect()
    }
}

fn session_in(file: PrivateFile) -> Session {
    let LoadedHomeApps {
        home_apps,
        failures,
        saver,
    } = HomeAppsFile(file).load();
    let (report, save_failures) = reported();
    let keeper = FileKeeper::start("home-apps", home_apps, saver, report)
        .unwrap_or_else(|error| panic!("{error}"));
    let choice = home_apps_choice(keeper.kept());
    Session {
        keeper,
        choice,
        load_failures: failures,
        save_failures,
    }
}

fn remembered(choice: &HomeAppsChoice) -> HomeApps<HomeApp> {
    choice.with(Clone::clone)
}

#[test]
fn a_missing_file_remembers_no_home_app() {
    let session = session_in(scratch_file("home-apps-missing"));

    assert_eq!(remembered(&session.choice), HomeApps::new());
    assert!(session.load_failures.is_empty());
}

#[test]
fn the_home_apps_the_app_held_last_and_hidden_home_are_remembered_by_the_next_choice() {
    let path = scratch_directory("home-apps-saved").join("file");
    let first = session_in(PrivateFile::at(path.clone()));

    first.choice.change(HomeAppsChange::Add(maps()));
    first.choice.change(HomeAppsChange::Select(charging()));
    first.choice.change(HomeAppsChange::Add(transit()));
    first.choice.change(HomeAppsChange::Remove(transit()));
    first.choice.change(HomeAppsChange::Hide);
    let held = remembered(&first.choice);
    assert!(first.ended().is_empty());

    let next = session_in(PrivateFile::at(path));
    let restored = remembered(&next.choice);
    assert_eq!(restored, held);
    assert_eq!(restored.listed(), [maps(), charging()]);
    assert_eq!(restored.active(), Some(&charging()));
    assert!(restored.is_hidden());
    assert_eq!(restored.removed(), [transit()]);
    assert!(next.load_failures.is_empty());
}

#[test]
fn an_app_of_the_vehicle_screen_held_by_home_is_remembered_beside_hosted_apps() {
    let path = scratch_directory("home-apps-included").join("file");
    let first = session_in(PrivateFile::at(path.clone()));

    first.choice.change(HomeAppsChange::Add(maps()));
    first.choice.change(HomeAppsChange::Select(vitals()));
    assert!(first.ended().is_empty());

    let next = session_in(PrivateFile::at(path));
    let restored = remembered(&next.choice);
    assert_eq!(restored.listed(), [maps(), vitals()]);
    assert_eq!(restored.active(), Some(&vitals()));
    assert!(next.load_failures.is_empty());
}

fn stored_text(file: &PrivateFile) -> Option<String> {
    file.read().unwrap_or_else(|error| panic!("{error}"))
}

fn file_holding(test: &str, stored: &str) -> PrivateFile {
    let file = scratch_file(test);
    file.replace(stored)
        .unwrap_or_else(|error| panic!("{error}"));
    file
}

#[test]
fn an_unreadable_file_is_reported_and_never_replaced_by_a_change_of_the_user() {
    let path = scratch_directory("home-apps-unreadable").join("file");
    let unreadable = [0xff, 0xfe, 0x00];
    fs::write(&path, unreadable).unwrap_or_else(|error| panic!("{error}"));
    let session = session_in(PrivateFile::at(path.clone()));
    assert!(matches!(
        session.load_failures.as_slice(),
        [HomeAppsFailure::Read(_)]
    ));

    session.choice.change(HomeAppsChange::Select(transit()));

    assert_eq!(remembered(&session.choice).listed(), [transit()]);
    let failures = session.ended();
    assert!(
        matches!(failures.as_slice(), [HomeAppsFailure::SaveRefused]),
        "{failures:?}"
    );
    let kept = fs::read(&path).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(kept, unreadable);
}

#[test]
fn a_file_that_is_not_toml_is_reported_and_never_replaced_by_a_change_of_the_user() {
    let invalid = "hidden = \n";
    let file = file_holding("home-apps-invalid", invalid);
    let session = session_in(file.clone());
    assert!(matches!(
        session.load_failures.as_slice(),
        [HomeAppsFailure::Malformed(_)]
    ));

    session.choice.change(HomeAppsChange::Select(transit()));

    assert_eq!(remembered(&session.choice).listed(), [transit()]);
    let failures = session.ended();
    assert!(
        matches!(failures.as_slice(), [HomeAppsFailure::SaveRefused]),
        "{failures:?}"
    );
    assert_eq!(stored_text(&file).as_deref(), Some(invalid));
}

#[test]
fn an_app_of_an_unknown_kind_or_with_an_unknown_field_is_reported_and_left_out_alone() {
    let stored = "\
hidden = true

[active]
kind = \"activity\"
package = \"org.example.charging\"
class = \"org.example.charging.Main\"

[[app]]
kind = \"widget\"
name = \"clock\"

[[app]]
kind = \"projected\"
provider = \"org.example.maps/org.example.maps.Home\"

[[app]]
kind = \"projected\"
provider = \"org.example.radio/org.example.radio.Home\"
station = \"jazz\"

[[app]]
kind = \"activity\"
package = \"org.example.charging\"
class = \"org.example.charging.Main\"

[[removed]]
kind = \"projected\"
provider = \"org.example.transit/org.example.transit.Home\"
";
    let file = file_holding("home-apps-unknown-entries", stored);
    let session = session_in(file.clone());

    let restored = remembered(&session.choice);
    assert_eq!(restored.listed(), [maps(), charging()]);
    assert_eq!(restored.active(), Some(&charging()));
    assert!(restored.is_hidden());
    assert_eq!(restored.removed(), [transit()]);
    assert!(matches!(
        session.load_failures.as_slice(),
        [HomeAppsFailure::Malformed(_), HomeAppsFailure::Malformed(_)]
    ));

    assert!(session.ended().is_empty());
    assert_eq!(stored_text(&file).as_deref(), Some(stored));
}

#[test]
fn a_file_from_an_older_build_with_removed_entries_loads_cleanly() {
    let inline_removed = "\
hidden = false
removed = [
    { kind = \"projected\", provider = \"org.example.transit/org.example.transit.Home\" },
]

[active]
kind = \"projected\"
provider = \"org.example.maps/org.example.maps.Home\"

[[app]]
kind = \"projected\"
provider = \"org.example.maps/org.example.maps.Home\"
";
    let table_removed = "\
hidden = false

[active]
kind = \"projected\"
provider = \"org.example.maps/org.example.maps.Home\"

[[app]]
kind = \"projected\"
provider = \"org.example.maps/org.example.maps.Home\"

[[removed]]
kind = \"projected\"
provider = \"org.example.transit/org.example.transit.Home\"
";
    for (name, stored) in [
        ("home-apps-legacy-inline-removed", inline_removed),
        ("home-apps-legacy-table-removed", table_removed),
    ] {
        let session = session_in(file_holding(name, stored));
        let restored = remembered(&session.choice);
        assert_eq!(restored.listed(), [maps()], "{name}");
        assert_eq!(restored.active(), Some(&maps()), "{name}");
        assert_eq!(restored.removed(), [transit()], "{name}");
        assert!(session.load_failures.is_empty(), "{name}");
        assert!(session.ended().is_empty(), "{name}");
    }
}

#[test]
fn a_partly_read_file_is_replaced_once_the_user_changes_the_home_apps_on_any_screen() {
    let stored = "\
hidden = false

[[app]]
kind = \"widget\"
name = \"clock\"

[[app]]
kind = \"projected\"
provider = \"org.example.maps/org.example.maps.Home\"
";
    let file = file_holding("home-apps-partly-read", stored);
    let session = session_in(file.clone());

    session.choice.change(HomeAppsChange::Select(maps()));
    let next_screen = session.next_screen();
    next_screen.change(HomeAppsChange::Add(transit()));

    assert_eq!(remembered(&next_screen).listed(), [maps(), transit()]);
    assert!(session.ended().is_empty());
    let saved = session_in(file);
    assert_eq!(remembered(&saved.choice).listed(), [maps(), transit()]);
    assert_eq!(remembered(&saved.choice).active(), Some(&maps()));
}

#[test]
fn an_app_with_an_empty_name_is_reported_and_left_out() {
    let stored = "\
hidden = false

[[app]]
kind = \"projected\"
provider = \"\"

[[app]]
kind = \"activity\"
package = \"\"
class = \"org.example.charging.Main\"

[[app]]
kind = \"activity\"
package = \"org.example.charging\"
class = \"\"

[[app]]
kind = \"projected\"
provider = \"org.example.maps/org.example.maps.Home\"
";
    let session = session_in(file_holding("home-apps-empty-names", stored));

    assert_eq!(remembered(&session.choice).listed(), [maps()]);
    assert_eq!(session.load_failures.len(), 3);
    assert!(
        (session.load_failures.iter())
            .all(|failure| matches!(failure, HomeAppsFailure::Malformed(_)))
    );
}

#[test]
fn a_change_that_cannot_be_saved_is_reported_and_still_holds_for_the_running_screen() {
    let path = (scratch_directory("home-apps-unwritable"))
        .join("missing")
        .join("file");
    let session = session_in(PrivateFile::at(path));

    session.choice.change(HomeAppsChange::Select(maps()));

    assert_eq!(remembered(&session.choice).active(), Some(&maps()));
    let failures = session.ended();
    assert!(
        matches!(failures.as_slice(), [HomeAppsFailure::Write(_)]),
        "{failures:?}"
    );
}
