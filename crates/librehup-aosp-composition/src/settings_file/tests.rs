// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::fs;

use librehup_settings_core::{
    AppearanceMode, ClockFormat, DisplayChange, DisplayChoice, DisplaySettings, DriverSide,
    KeyboardChange, KeyboardLayout, KeyboardPosition, KeyboardSettings, LayoutError, Settings,
    SettingsChange, TaskbarEdge,
};

use super::{LoadedSettings, SettingsFailure, SettingsFile, UnreadSettingsFile};
use crate::file_keeper::Saver;
use crate::private_file::PrivateFile;
use crate::private_file::tests::{scratch_directory, scratch_file};

fn layout(id: &str) -> KeyboardLayout {
    KeyboardLayout::new(id)
}

fn offered() -> Vec<KeyboardLayout> {
    ["en-us-qwerty", "de-qwertz", "fr-azerty"]
        .into_iter()
        .map(layout)
        .collect()
}

fn defaults() -> Settings {
    let keyboard = KeyboardSettings::offering(offered()).unwrap_or_else(|error| panic!("{error}"));
    Settings::new(DisplaySettings::default(), keyboard)
}

fn loaded(file: &PrivateFile) -> LoadedSettings {
    SettingsFile::new(file.clone())
        .load(offered())
        .unwrap_or_else(|error| panic!("{error}"))
}

fn saved_after_load(file: &PrivateFile, settings: &Settings) -> Result<(), SettingsFailure> {
    loaded(file).saver.save(settings)
}

fn stored_table(file: &PrivateFile) -> toml::Table {
    let text = stored_text(file).unwrap_or_default();
    toml::from_str(&text).unwrap_or_else(|error| panic!("{error}"))
}

fn table(text: &str) -> toml::Table {
    toml::from_str(text).unwrap_or_else(|error| panic!("{error}"))
}

fn failed_keys(failures: &[SettingsFailure]) -> Vec<Option<&'static str>> {
    (failures.iter())
        .map(|failure| match failure {
            SettingsFailure::Malformed { key, .. } => *key,
            other => panic!("not a malformed value: {other:?}"),
        })
        .collect()
}

fn changed(settings: &Settings, changes: impl IntoIterator<Item = SettingsChange>) -> Settings {
    changes
        .into_iter()
        .fold(settings.clone(), |settings, change| {
            settings
                .with(change)
                .unwrap_or_else(|error| panic!("{error}"))
        })
}

fn file_holding(test: &str, stored: &str) -> PrivateFile {
    let file = scratch_file(test);
    file.replace(stored)
        .unwrap_or_else(|error| panic!("{error}"));
    file
}

fn stored_text(file: &PrivateFile) -> Option<String> {
    file.read().unwrap_or_else(|error| panic!("{error}"))
}

#[test]
fn a_missing_file_loads_the_defaults_without_a_failure() {
    let LoadedSettings {
        settings, failures, ..
    } = loaded(&scratch_file("settings-missing"));

    assert_eq!(settings, defaults());
    assert!(failures.is_empty());
}

#[test]
fn saved_settings_load_again_exactly() {
    let file = scratch_file("settings-saved");
    let saved = changed(
        &defaults(),
        [
            SettingsChange::Display(DisplayChange::Choice(DisplayChoice::TaskbarEdge(
                TaskbarEdge::Side,
            ))),
            SettingsChange::Display(DisplayChange::Choice(DisplayChoice::DriverSide(
                DriverSide::Right,
            ))),
            SettingsChange::Display(DisplayChange::Choice(DisplayChoice::ClockFormat(
                ClockFormat::TwentyFourHour,
            ))),
            SettingsChange::Display(DisplayChange::Choice(DisplayChoice::AppearanceMode(
                AppearanceMode::Dark,
            ))),
            SettingsChange::Display(DisplayChange::ThemedIcons(true)),
            SettingsChange::Keyboard(KeyboardChange::AutomaticCapitals(false)),
            SettingsChange::Keyboard(KeyboardChange::KeyPreview(false)),
            SettingsChange::Keyboard(KeyboardChange::Position(KeyboardPosition::FullWidth)),
            SettingsChange::Keyboard(KeyboardChange::AddLayout(layout("fr-azerty"))),
            SettingsChange::Keyboard(KeyboardChange::AddLayout(layout("de-qwertz"))),
            SettingsChange::Keyboard(KeyboardChange::PreferLayout(layout("de-qwertz"))),
        ],
    );

    let saving = saved_after_load(&file, &saved);

    assert!(saving.is_ok(), "{saving:?}");
    let LoadedSettings {
        settings, failures, ..
    } = loaded(&file);
    assert_eq!(settings, saved);
    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn a_save_replaces_the_settings_saved_before() {
    let file = scratch_file("settings-replaced");
    let first = changed(
        &defaults(),
        [SettingsChange::Display(DisplayChange::Choice(
            DisplayChoice::TaskbarEdge(TaskbarEdge::Side),
        ))],
    );
    let second = changed(
        &first,
        [SettingsChange::Display(DisplayChange::Choice(
            DisplayChoice::TaskbarEdge(TaskbarEdge::Bottom),
        ))],
    );

    let mut saver = loaded(&file).saver;
    for settings in [&first, &second] {
        let saving = saver.save(settings);
        assert!(saving.is_ok(), "{saving:?}");
    }

    assert_eq!(loaded(&file).settings, second);
}

#[test]
fn the_file_spells_each_value_by_its_stable_name() {
    let file = scratch_file("settings-spelled");
    let saved = changed(
        &defaults(),
        [
            SettingsChange::Display(DisplayChange::Choice(DisplayChoice::TaskbarEdge(
                TaskbarEdge::Side,
            ))),
            SettingsChange::Display(DisplayChange::Choice(DisplayChoice::DriverSide(
                DriverSide::Right,
            ))),
            SettingsChange::Display(DisplayChange::Choice(DisplayChoice::ClockFormat(
                ClockFormat::TwelveHour,
            ))),
            SettingsChange::Display(DisplayChange::Choice(DisplayChoice::AppearanceMode(
                AppearanceMode::Light,
            ))),
            SettingsChange::Display(DisplayChange::ThemedIcons(true)),
            SettingsChange::Keyboard(KeyboardChange::AutomaticCapitals(false)),
            SettingsChange::Keyboard(KeyboardChange::KeyPreview(false)),
            SettingsChange::Keyboard(KeyboardChange::Position(KeyboardPosition::DriverSide)),
            SettingsChange::Keyboard(KeyboardChange::AddLayout(layout("fr-azerty"))),
            SettingsChange::Keyboard(KeyboardChange::PreferLayout(layout("fr-azerty"))),
        ],
    );

    let saving = saved_after_load(&file, &saved);

    assert!(saving.is_ok(), "{saving:?}");
    let expected = table(
        "\
taskbar-edge = \"side\"
driver-side = \"right\"
clock-format = \"twelve-hour\"
appearance-mode = \"light\"
themed-icons = true
automatic-capitals = false
key-preview = false
keyboard-position = \"driver-side\"
keyboard-layouts = [\"fr-azerty\", \"en-us-qwerty\"]
preferred-keyboard-layout = \"fr-azerty\"
",
    );
    assert_eq!(stored_table(&file), expected);
}

#[test]
fn a_save_writes_only_the_values_that_changed() {
    let file = scratch_file("settings-only-changed");
    let saved = changed(
        &defaults(),
        [SettingsChange::Display(DisplayChange::Choice(
            DisplayChoice::ClockFormat(ClockFormat::TwentyFourHour),
        ))],
    );

    let saving = saved_after_load(&file, &saved);

    assert!(saving.is_ok(), "{saving:?}");
    assert_eq!(
        stored_table(&file),
        table("clock-format = \"twenty-four-hour\"\n")
    );
}

#[test]
fn a_file_that_is_not_toml_is_reported_and_loads_the_defaults() {
    let invalid = "taskbar-edge = \n";
    let file = file_holding("settings-invalid", invalid);

    let LoadedSettings {
        settings, failures, ..
    } = loaded(&file);

    assert_eq!(settings, defaults());
    assert_eq!(failed_keys(&failures), [None]);
    assert_eq!(stored_text(&file).as_deref(), Some(invalid));
}

#[test]
fn an_unreadable_file_is_reported_and_loads_the_defaults() {
    let path = scratch_directory("settings-unreadable").join("file");
    fs::write(&path, [0xff, 0xfe, 0x00]).unwrap_or_else(|error| panic!("{error}"));

    let LoadedSettings {
        settings, failures, ..
    } = loaded(&PrivateFile::at(path));

    assert_eq!(settings, defaults());
    assert!(matches!(failures.as_slice(), [SettingsFailure::Read(_)]));
}

#[test]
fn an_unreadable_file_is_not_replaced_by_a_later_change() {
    let unreadable = [0xff, 0xfe, 0x00];
    let path = scratch_directory("settings-unreadable-kept").join("file");
    fs::write(&path, unreadable).unwrap_or_else(|error| panic!("{error}"));
    let LoadedSettings {
        settings,
        mut saver,
        ..
    } = loaded(&PrivateFile::at(path.clone()));

    let saving = saver.save(&changed(
        &settings,
        [SettingsChange::Display(DisplayChange::ThemedIcons(true))],
    ));

    assert!(matches!(
        saving,
        Err(SettingsFailure::SaveRefused(UnreadSettingsFile::ReadFailed))
    ));
    assert_eq!(
        fs::read(&path).unwrap_or_else(|error| panic!("{error}")),
        unreadable
    );
}

#[test]
fn a_file_that_is_not_toml_is_not_replaced_by_a_later_change() {
    let invalid = "taskbar-edge = \n";
    let file = file_holding("settings-invalid-kept", invalid);
    let LoadedSettings {
        settings,
        mut saver,
        ..
    } = loaded(&file);

    let saving = saver.save(&changed(
        &settings,
        [SettingsChange::Display(DisplayChange::ThemedIcons(true))],
    ));

    assert!(matches!(
        saving,
        Err(SettingsFailure::SaveRefused(UnreadSettingsFile::NotToml))
    ));
    assert_eq!(stored_text(&file).as_deref(), Some(invalid));
}

#[test]
fn each_malformed_value_is_reported_and_has_its_default_while_the_others_load() {
    let file = file_holding(
        "settings-malformed-values",
        "\
taskbar-edge = \"top\"
driver-side = \"right\"
clock-format = 24
appearance-mode = \"sepia\"
themed-icons = \"yes\"
automatic-capitals = false
key-preview = 1
keyboard-position = \"full-width\"
keyboard-layouts = [\"de-qwertz\", 7, \"fr-azerty\"]
preferred-keyboard-layout = \"fr-azerty\"
",
    );

    let LoadedSettings {
        settings, failures, ..
    } = loaded(&file);

    let display = settings.display();
    assert_eq!(display.taskbar_edge(), TaskbarEdge::Bottom);
    assert_eq!(display.driver_side(), DriverSide::Right);
    assert_eq!(display.clock_format(), ClockFormat::Automatic);
    assert_eq!(display.appearance_mode(), AppearanceMode::Automatic);
    assert!(!display.themed_icons());
    let keyboard = settings.keyboard();
    assert!(!keyboard.automatic_capitals());
    assert!(keyboard.key_preview());
    assert_eq!(keyboard.keyboard_position(), KeyboardPosition::FullWidth);
    assert_eq!(
        keyboard.added_layouts(),
        [layout("fr-azerty"), layout("de-qwertz")]
    );
    assert_eq!(keyboard.preferred_layout(), &layout("fr-azerty"));
    assert_eq!(
        failed_keys(&failures),
        [
            Some("taskbar-edge"),
            Some("clock-format"),
            Some("appearance-mode"),
            Some("themed-icons"),
            Some("keyboard-layouts"),
            Some("key-preview"),
        ]
    );
}

#[test]
fn a_save_keeps_unknown_values_and_the_malformed_values_it_does_not_change() {
    let file = file_holding(
        "settings-kept-unknown",
        "\
taskbar-edge = \"top\"
clock-format = 24
notification-display = true

[home]
active = \"org.example.maps\"
",
    );
    let LoadedSettings {
        settings,
        mut saver,
        ..
    } = loaded(&file);

    let saving = saver.save(&changed(
        &settings,
        [SettingsChange::Display(DisplayChange::Choice(
            DisplayChoice::ClockFormat(ClockFormat::TwelveHour),
        ))],
    ));

    assert!(saving.is_ok(), "{saving:?}");
    let expected = table(
        "\
taskbar-edge = \"top\"
clock-format = \"twelve-hour\"
notification-display = true

[home]
active = \"org.example.maps\"
",
    );
    assert_eq!(stored_table(&file), expected);
}

#[test]
fn values_the_file_holds_beyond_the_settings_are_left_out_without_a_failure() {
    let file = file_holding(
        "settings-unknown-values",
        "\
taskbar-edge = \"side\"
notification-display = true

[home]
active = \"org.example.maps\"
",
    );

    let LoadedSettings {
        settings, failures, ..
    } = loaded(&file);

    assert_eq!(settings.display().taskbar_edge(), TaskbarEdge::Side);
    assert_eq!(settings.keyboard(), defaults().keyboard());
    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn layouts_that_are_no_longer_offered_are_reported_and_the_first_kept_one_is_preferred() {
    let file = file_holding(
        "settings-unshipped-layouts",
        "\
keyboard-layouts = [\"xx-gone\", \"fr-azerty\", \"fr-azerty\", \"de-qwertz\"]
preferred-keyboard-layout = \"xx-gone\"
",
    );

    let LoadedSettings {
        settings, failures, ..
    } = loaded(&file);

    let keyboard = settings.keyboard();
    assert_eq!(
        keyboard.added_layouts(),
        [layout("fr-azerty"), layout("de-qwertz")]
    );
    assert_eq!(keyboard.preferred_layout(), &layout("fr-azerty"));
    assert!(
        matches!(failures.as_slice(), [SettingsFailure::LayoutNotOffered(gone)] if gone == &layout("xx-gone")),
        "{failures:?}"
    );
}

#[test]
fn layouts_that_are_no_longer_offered_stay_in_the_file_when_another_setting_changes() {
    let stored = "\
keyboard-layouts = [\"xx-gone\", \"fr-azerty\"]
preferred-keyboard-layout = \"xx-gone\"
";
    let file = file_holding("settings-unoffered-untouched", stored);
    let LoadedSettings {
        settings,
        mut saver,
        ..
    } = loaded(&file);

    let saving = saver.save(&changed(
        &settings,
        [SettingsChange::Display(DisplayChange::ThemedIcons(true))],
    ));

    assert!(saving.is_ok(), "{saving:?}");
    let expected = table(&format!("{stored}themed-icons = true\n"));
    assert_eq!(stored_table(&file), expected);
}

#[test]
fn layouts_that_are_no_longer_offered_stay_in_the_file_when_a_layout_is_added() {
    let file = file_holding(
        "settings-unoffered-added",
        "\
keyboard-layouts = [\"xx-gone\", \"fr-azerty\", 7]
preferred-keyboard-layout = \"xx-gone\"
",
    );
    let LoadedSettings {
        settings,
        mut saver,
        ..
    } = loaded(&file);

    let saving = saver.save(&changed(
        &settings,
        [SettingsChange::Keyboard(KeyboardChange::AddLayout(layout(
            "de-qwertz",
        )))],
    ));

    assert!(saving.is_ok(), "{saving:?}");
    let expected = table(
        "\
keyboard-layouts = [\"fr-azerty\", \"de-qwertz\", \"xx-gone\", 7]
preferred-keyboard-layout = \"xx-gone\"
",
    );
    assert_eq!(stored_table(&file), expected);
}

#[test]
fn no_layout_kept_from_the_file_loads_the_default_layout() {
    let file = file_holding(
        "settings-no-kept-layout",
        "keyboard-layouts = [\"xx-gone\"]\n",
    );

    let keyboard = loaded(&file).settings.keyboard().clone();

    assert_eq!(&keyboard, defaults().keyboard());
}

#[test]
fn appearance_mode_round_trips_every_variant_and_defaults_when_omitted() {
    let file = scratch_file("settings-appearance-modes");
    let mut saver = loaded(&file).saver;
    for (mode, expected) in [
        (AppearanceMode::Light, "light"),
        (AppearanceMode::Dark, "dark"),
        (AppearanceMode::Automatic, "automatic"),
    ] {
        let updated = changed(
            &defaults(),
            [SettingsChange::Display(DisplayChange::Choice(
                DisplayChoice::AppearanceMode(mode),
            ))],
        );
        let saving = saver.save(&updated);
        assert!(saving.is_ok(), "{mode:?}: {saving:?}");
        assert_eq!(
            stored_table(&file),
            table(&format!("appearance-mode = \"{expected}\"\n"))
        );
        let LoadedSettings {
            settings, failures, ..
        } = loaded(&file);
        assert_eq!(settings.display().appearance_mode(), mode);
        assert!(failures.is_empty(), "{mode:?}: {failures:?}");
    }

    let without_key = file_holding("settings-appearance-omitted", "taskbar-edge = \"side\"\n");
    let LoadedSettings {
        settings, failures, ..
    } = loaded(&without_key);
    assert_eq!(
        settings.display().appearance_mode(),
        AppearanceMode::Automatic
    );
    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn loading_with_no_offered_layout_is_refused() {
    let loading = SettingsFile::new(scratch_file("settings-no-offered")).load(Vec::new());

    assert!(matches!(loading, Err(LayoutError::NoLayoutOffered)));
}
