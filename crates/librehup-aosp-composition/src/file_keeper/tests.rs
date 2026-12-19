// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::sync::mpsc::{self, Receiver};

use librehup_settings_core::{
    DisplayChange, DisplayChoice, DriverSide, KeyboardLayout, Settings, SettingsChange, TaskbarEdge,
};

use super::FileKeeper;
use crate::private_file::PrivateFile;
use crate::private_file::tests::{scratch_directory, scratch_file};
use crate::settings_file::{LoadedSettings, SettingsFailure, SettingsFile, SettingsSaver};

fn loaded(file: &PrivateFile) -> LoadedSettings {
    SettingsFile::new(file.clone())
        .load(vec![KeyboardLayout::new("en-us-qwerty")])
        .unwrap_or_else(|error| panic!("{error}"))
}

pub(crate) fn reported<F: Send + 'static>() -> (impl Fn(F) + Clone + Send + 'static, Receiver<F>) {
    let (reported, failures) = mpsc::channel();
    let report = move |failure| {
        reported
            .send(failure)
            .unwrap_or_else(|error| panic!("{error}"));
    };
    (report, failures)
}

fn keeper_of(file: &PrivateFile) -> (FileKeeper<SettingsSaver>, Receiver<SettingsFailure>) {
    let LoadedSettings {
        settings, saver, ..
    } = loaded(file);
    let (report, failures) = reported();
    let keeper = FileKeeper::start("settings", settings, saver, report);
    (keeper.unwrap_or_else(|error| panic!("{error}")), failures)
}

fn changed(settings: &Settings, change: SettingsChange) -> Settings {
    settings
        .with(change)
        .unwrap_or_else(|error| panic!("{error}"))
}

#[test]
fn the_last_kept_change_is_current_and_saved_by_the_time_the_keeper_ends() {
    let file = scratch_file("settings-keeper-saved");
    let (keeper, failures) = keeper_of(&file);
    let kept = keeper.kept();
    let side = changed(
        &kept.current(),
        SettingsChange::Display(DisplayChange::Choice(DisplayChoice::TaskbarEdge(
            TaskbarEdge::Side,
        ))),
    );
    let right = changed(
        &side,
        SettingsChange::Display(DisplayChange::Choice(DisplayChoice::DriverSide(
            DriverSide::Right,
        ))),
    );

    kept.keep(&side);
    kept.keep(&right);

    assert_eq!(kept.current(), right);
    drop(keeper);
    assert_eq!(loaded(&file).settings, right);
    assert_eq!(failures.iter().count(), 0);
}

#[test]
fn a_save_that_fails_is_reported_and_the_kept_settings_stay_current() {
    let directory = scratch_directory("settings-keeper-unsaved");
    let file = PrivateFile::at(directory.join("missing-directory").join("file"));
    let (keeper, failures) = keeper_of(&file);
    let kept = keeper.kept();
    let themed = changed(
        &kept.current(),
        SettingsChange::Display(DisplayChange::ThemedIcons(true)),
    );

    kept.keep(&themed);
    drop(keeper);

    assert_eq!(kept.current(), themed);
    let failures: Vec<SettingsFailure> = failures.iter().collect();
    assert!(
        matches!(failures.as_slice(), [SettingsFailure::Write(_)]),
        "{failures:?}"
    );
}
