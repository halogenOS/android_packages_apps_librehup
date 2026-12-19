// SPDX-License-Identifier: GPL-3.0-only

use librehup_settings_core::{
    AppearanceMode, Clock, ClockFormat, DisplayChange, DisplayChoice, DisplaySetting,
    DisplaySettings, DriverSide, HalfOfDay, HourCycle, KeyboardChange, KeyboardLayout,
    KeyboardPosition, KeyboardSettings, LayoutError, RememberedDisplay, RememberedKeyboard,
    RestoredKeyboard, Settings, SettingsChange, Side, TaskbarEdge, TimeOfDay, TimeOfDayError,
};

fn layout(value: &str) -> KeyboardLayout {
    KeyboardLayout::new(value)
}

fn layouts(values: &[&str]) -> Vec<KeyboardLayout> {
    values.iter().map(|value| layout(value)).collect()
}

fn keyboard_with_layouts(offered: &[&str], added: &[&str], preferred: &str) -> KeyboardSettings {
    match KeyboardSettings::new(layouts(offered), layouts(added), layout(preferred)) {
        Ok(keyboard) => keyboard,
        Err(error) => panic!("valid keyboard layouts rejected: {error}"),
    }
}

fn english_and_german_of_three() -> KeyboardSettings {
    keyboard_with_layouts(
        &["English", "Deutsch", "Français"],
        &["English", "Deutsch"],
        "English",
    )
}

fn offering(values: &[&str]) -> KeyboardSettings {
    match KeyboardSettings::offering(layouts(values)) {
        Ok(keyboard) => keyboard,
        Err(error) => panic!("offered keyboard layouts rejected: {error}"),
    }
}

fn changed(settings: &Settings, change: SettingsChange) -> Settings {
    settings
        .with(change)
        .unwrap_or_else(|error| panic!("valid change refused: {error}"))
}

#[test]
fn defaults_follow_the_vehicle_and_the_device_and_offer_the_first_layout() {
    let settings = Settings::new(
        DisplaySettings::default(),
        offering(&["en-qwerty", "de-qwertz"]),
    );

    assert_eq!(settings.display().taskbar_edge(), TaskbarEdge::Bottom);
    assert_eq!(settings.display().driver_side(), DriverSide::Automatic);
    assert_eq!(settings.display().clock_format(), ClockFormat::Automatic);
    assert_eq!(
        settings.display().appearance_mode(),
        AppearanceMode::Automatic
    );
    assert!(!settings.display().themed_icons());
    assert!(settings.keyboard().automatic_capitals());
    assert!(settings.keyboard().key_preview());
    assert_eq!(
        settings.keyboard().keyboard_position(),
        KeyboardPosition::FullWidth
    );
    assert_eq!(
        settings.keyboard().offered_layouts(),
        layouts(&["en-qwerty", "de-qwertz"])
    );
    assert_eq!(settings.keyboard().added_layouts(), layouts(&["en-qwerty"]));
    assert_eq!(settings.keyboard().preferred_layout(), &layout("en-qwerty"));
}

#[test]
fn a_keyboard_needs_an_offered_layout() {
    assert_eq!(
        KeyboardSettings::offering(Vec::new()),
        Err(LayoutError::NoLayoutOffered)
    );
}

#[test]
fn display_updates_replace_each_selected_value() {
    let mut display = DisplaySettings::default();

    display.set_taskbar_edge(TaskbarEdge::Side);
    display.set_driver_side(DriverSide::Right);
    display.set_driver_side(DriverSide::Automatic);
    display.set_clock_format(ClockFormat::TwelveHour);
    display.set_clock_format(ClockFormat::Automatic);
    display.set_appearance_mode(AppearanceMode::Dark);
    display.set_appearance_mode(AppearanceMode::Light);
    display.set_appearance_mode(AppearanceMode::Automatic);
    display.set_themed_icons(true);
    display.set_themed_icons(false);

    assert_eq!(display.taskbar_edge(), TaskbarEdge::Side);
    assert_eq!(display.driver_side(), DriverSide::Automatic);
    assert_eq!(display.clock_format(), ClockFormat::Automatic);
    assert_eq!(display.appearance_mode(), AppearanceMode::Automatic);
    assert!(!display.themed_icons());
}

#[test]
fn each_settings_change_replaces_only_its_own_value() {
    let before = Settings::new(DisplaySettings::default(), english_and_german_of_three());
    let side = changed(
        &before,
        SettingsChange::Display(DisplayChoice::TaskbarEdge(TaskbarEdge::Side).into()),
    );
    assert_eq!(side.display().taskbar_edge(), TaskbarEdge::Side);
    assert_eq!(side.keyboard(), before.keyboard());

    let themed = changed(
        &before,
        SettingsChange::Display(DisplayChange::ThemedIcons(true)),
    );
    assert!(themed.display().themed_icons());
    assert_eq!(
        themed.display().taskbar_edge(),
        before.display().taskbar_edge()
    );

    let docked = changed(
        &before,
        SettingsChange::Keyboard(KeyboardChange::Position(KeyboardPosition::DriverSide)),
    );
    assert_eq!(
        docked.keyboard().keyboard_position(),
        KeyboardPosition::DriverSide
    );
    assert_eq!(docked.display(), before.display());

    let quiet = changed(
        &before,
        SettingsChange::Keyboard(KeyboardChange::KeyPreview(false)),
    );
    let lower = changed(
        &quiet,
        SettingsChange::Keyboard(KeyboardChange::AutomaticCapitals(false)),
    );
    assert!(!lower.keyboard().key_preview() && !lower.keyboard().automatic_capitals());
}

#[test]
fn keyboard_layout_changes_add_prefer_and_remove_through_the_settings() {
    let before = Settings::new(DisplaySettings::default(), english_and_german_of_three());
    let french = layout("Français");
    let keyboard = |change| SettingsChange::Keyboard(change);

    let added = changed(&before, keyboard(KeyboardChange::AddLayout(french.clone())));
    let preferred = changed(
        &added,
        keyboard(KeyboardChange::PreferLayout(french.clone())),
    );
    let removed = changed(
        &preferred,
        keyboard(KeyboardChange::RemoveLayout(layout("English"))),
    );

    assert_eq!(
        added.keyboard().added_layouts(),
        layouts(&["English", "Deutsch", "Français"])
    );
    assert_eq!(
        preferred.keyboard().added_layouts(),
        layouts(&["Français", "English", "Deutsch"])
    );
    assert_eq!(
        removed.keyboard().added_layouts(),
        layouts(&["Français", "Deutsch"])
    );
    assert_eq!(removed.keyboard().preferred_layout(), &french);
}

#[test]
fn a_refused_keyboard_change_leaves_the_settings_as_they_are() {
    let before = Settings::new(DisplaySettings::default(), english_and_german_of_three());
    let preferred = layout("English");

    assert_eq!(
        before.with(SettingsChange::Keyboard(KeyboardChange::RemoveLayout(
            preferred.clone()
        ))),
        Err(LayoutError::PreferredLayoutRemoval(preferred))
    );
}

#[test]
fn restored_display_settings_keep_each_remembered_value_and_default_the_rest() {
    let remembered = RememberedDisplay {
        taskbar_edge: Some(TaskbarEdge::Side),
        clock_format: Some(ClockFormat::TwelveHour),
        appearance_mode: Some(AppearanceMode::Dark),
        ..RememberedDisplay::default()
    };

    let restored = DisplaySettings::restored(remembered);

    assert_eq!(restored.taskbar_edge(), TaskbarEdge::Side);
    assert_eq!(restored.clock_format(), ClockFormat::TwelveHour);
    assert_eq!(restored.appearance_mode(), AppearanceMode::Dark);
    assert_eq!(
        restored.driver_side(),
        DisplaySettings::default().driver_side()
    );
    assert_eq!(
        DisplaySettings::restored(RememberedDisplay::default()),
        DisplaySettings::default()
    );
}

#[test]
fn a_restored_keyboard_keeps_the_remembered_layouts_that_are_still_offered() {
    let remembered = RememberedKeyboard {
        automatic_capitals: Some(false),
        key_preview: None,
        position: Some(KeyboardPosition::DriverSide),
        added_layouts: layouts(&["Gone", "Deutsch", "English", "Deutsch"]),
        preferred_layout: Some(layout("English")),
    };

    let restored =
        KeyboardSettings::restored(layouts(&["English", "Deutsch", "Français"]), remembered);

    let RestoredKeyboard {
        settings: restored,
        unoffered_layouts,
    } = restored.unwrap_or_else(|error| panic!("restore refused: {error}"));
    assert_eq!(unoffered_layouts, layouts(&["Gone"]));
    assert_eq!(restored.added_layouts(), layouts(&["English", "Deutsch"]));
    assert_eq!(restored.preferred_layout(), &layout("English"));
    assert!(!restored.automatic_capitals());
    assert!(restored.key_preview());
    assert_eq!(restored.keyboard_position(), KeyboardPosition::DriverSide);
}

#[test]
fn a_restored_keyboard_falls_back_to_a_kept_layout_or_the_first_offered_one() {
    let offered = layouts(&["English", "Deutsch"]);
    let preferred_gone = RememberedKeyboard {
        added_layouts: layouts(&["Deutsch"]),
        preferred_layout: Some(layout("Gone")),
        ..RememberedKeyboard::default()
    };
    let nothing_kept = RememberedKeyboard {
        added_layouts: layouts(&["Gone"]),
        preferred_layout: Some(layout("Gone")),
        ..RememberedKeyboard::default()
    };

    let first_kept = KeyboardSettings::restored(offered.clone(), preferred_gone);
    let default = KeyboardSettings::restored(offered.clone(), nothing_kept);

    let first_kept = first_kept.unwrap_or_else(|error| panic!("restore refused: {error}"));
    assert_eq!(first_kept.settings.preferred_layout(), &layout("Deutsch"));
    assert_eq!(
        default.map(|restored| restored.settings),
        KeyboardSettings::offering(offered)
    );
}

#[test]
fn a_display_change_returns_settings_that_differ_only_in_that_setting() {
    let mut original = DisplaySettings::default();
    original.set_themed_icons(true);
    let before = original.clone();

    for setting in DisplaySetting::ranked() {
        for change in setting.values() {
            assert_eq!(change.setting(), setting);
            let changed = original.with(change);
            assert_eq!(changed.value_of(setting), change);
            assert_eq!(changed.themed_icons(), original.themed_icons());
            for other in DisplaySetting::ranked() {
                if other != setting {
                    assert_eq!(changed.value_of(other), original.value_of(other));
                }
            }
        }
    }
    assert_eq!(original, before);
}

#[test]
fn every_display_setting_lists_its_current_value_once() {
    let display = DisplaySettings::default();
    for setting in DisplaySetting::ranked() {
        let current = display.value_of(setting);
        let listed = setting
            .values()
            .into_iter()
            .filter(|value| *value == current);
        assert_eq!(listed.count(), 1);
    }
}

#[test]
fn an_automatic_driver_side_follows_the_vehicle_and_a_chosen_side_does_not() {
    for reported in [Side::Left, Side::Right] {
        assert_eq!(DriverSide::Automatic.side(Some(reported)), reported);
        assert_eq!(DriverSide::Left.side(Some(reported)), Side::Left);
        assert_eq!(DriverSide::Right.side(Some(reported)), Side::Right);
    }
}

#[test]
fn an_automatic_clock_follows_the_device_and_a_chosen_format_does_not() {
    for device in [HourCycle::TwelveHour, HourCycle::TwentyFourHour] {
        assert_eq!(ClockFormat::Automatic.hour_cycle(device), device);
        assert_eq!(
            ClockFormat::TwelveHour.hour_cycle(device),
            HourCycle::TwelveHour
        );
        assert_eq!(
            ClockFormat::TwentyFourHour.hour_cycle(device),
            HourCycle::TwentyFourHour
        );
    }
}

#[test]
fn a_twelve_hour_clock_shows_midnight_and_noon_as_twelve_with_their_half_of_the_day()
-> Result<(), TimeOfDayError> {
    let shown = |hour, hour_cycle| -> Result<(String, Option<HalfOfDay>), TimeOfDayError> {
        let clock = Clock {
            time: TimeOfDay::new(hour, 5)?,
            hour_cycle,
        };
        Ok((clock.to_string(), clock.half_of_day()))
    };
    let twelve = |time: &str, half| (time.to_owned(), Some(half));
    let twenty_four = |time: &str| (time.to_owned(), None);

    assert_eq!(
        shown(0, HourCycle::TwelveHour)?,
        twelve("12:05", HalfOfDay::Am)
    );
    assert_eq!(
        shown(11, HourCycle::TwelveHour)?,
        twelve("11:05", HalfOfDay::Am)
    );
    assert_eq!(
        shown(12, HourCycle::TwelveHour)?,
        twelve("12:05", HalfOfDay::Pm)
    );
    assert_eq!(
        shown(13, HourCycle::TwelveHour)?,
        twelve("1:05", HalfOfDay::Pm)
    );
    assert_eq!(shown(0, HourCycle::TwentyFourHour)?, twenty_four("00:05"));
    assert_eq!(shown(13, HourCycle::TwentyFourHour)?, twenty_four("13:05"));
    assert_eq!(HalfOfDay::Am.to_string(), "AM");
    assert_eq!(HalfOfDay::Pm.to_string(), "PM");
    Ok(())
}

#[test]
fn a_time_of_day_lies_within_one_day() {
    assert_eq!(TimeOfDay::new(24, 0), Err(TimeOfDayError::Hour(24)));
    assert_eq!(TimeOfDay::new(23, 60), Err(TimeOfDayError::Minute(60)));
    assert!(TimeOfDay::new(23, 59).is_ok_and(|time| (time.hour(), time.minute()) == (23, 59)));
}

#[test]
fn keyboard_controls_replace_each_selected_value() {
    let mut keyboard = english_and_german_of_three();

    keyboard.set_automatic_capitals(false);
    keyboard.set_key_preview(false);
    keyboard.set_keyboard_position(KeyboardPosition::DriverSide);
    assert!(!keyboard.automatic_capitals());
    assert!(!keyboard.key_preview());
    assert_eq!(keyboard.keyboard_position(), KeyboardPosition::DriverSide);

    keyboard.set_automatic_capitals(true);
    keyboard.set_key_preview(true);
    keyboard.set_keyboard_position(KeyboardPosition::FullWidth);
    assert!(keyboard.automatic_capitals());
    assert!(keyboard.key_preview());
    assert_eq!(keyboard.keyboard_position(), KeyboardPosition::FullWidth);
}

#[test]
fn keyboard_positions_rank_the_driver_side_first() {
    assert_eq!(
        KeyboardPosition::ranked(),
        [KeyboardPosition::DriverSide, KeyboardPosition::FullWidth]
    );
}

#[test]
fn the_platform_can_supply_its_offered_layouts() {
    let keyboard = keyboard_with_layouts(
        &["Norsk", "Español", "Polski", "Suomi"],
        &["Norsk", "Español", "Polski"],
        "Español",
    );

    assert_eq!(
        keyboard.offered_layouts(),
        layouts(&["Norsk", "Español", "Polski", "Suomi"])
    );
    assert_eq!(
        keyboard.added_layouts(),
        layouts(&["Español", "Norsk", "Polski"])
    );
    assert_eq!(keyboard.preferred_layout(), &layout("Español"));
}

#[test]
fn construction_rejects_layouts_outside_their_valid_sets() {
    let unknown = layout("Unknown");
    assert_eq!(
        KeyboardSettings::new(
            layouts(&["English"]),
            layouts(&["Unknown"]),
            unknown.clone(),
        ),
        Err(LayoutError::LayoutNotOffered(unknown.clone()))
    );
    assert_eq!(
        KeyboardSettings::new(
            layouts(&["English", "Deutsch"]),
            layouts(&["English"]),
            layout("Deutsch"),
        ),
        Err(LayoutError::LayoutNotAdded(layout("Deutsch")))
    );
    assert_eq!(
        KeyboardSettings::new(
            layouts(&["English", "English"]),
            layouts(&["English"]),
            unknown,
        ),
        Err(LayoutError::LayoutAlreadyOffered(layout("English")))
    );
    assert_eq!(
        KeyboardSettings::new(
            layouts(&["English"]),
            layouts(&["English", "English"]),
            layout("English"),
        ),
        Err(LayoutError::LayoutAlreadyAdded(layout("English")))
    );
}

#[test]
fn an_offered_layout_can_be_added_and_preferred() {
    let mut keyboard = english_and_german_of_three();
    let french = layout("Français");

    assert!(keyboard.add_layout(french.clone()).is_ok());
    assert_eq!(
        keyboard.added_layouts(),
        layouts(&["English", "Deutsch", "Français"])
    );
    assert!(keyboard.prefer_layout(french.clone()).is_ok());
    assert_eq!(keyboard.preferred_layout(), &french);
    assert_eq!(
        keyboard.added_layouts(),
        layouts(&["Français", "English", "Deutsch"])
    );
}

#[test]
fn preferring_a_layout_preserves_the_other_layout_order() {
    let mut keyboard = keyboard_with_layouts(
        &["Norsk", "Español", "Polski", "Suomi"],
        &["Norsk", "Español", "Polski"],
        "Norsk",
    );

    assert!(keyboard.prefer_layout(layout("Español")).is_ok());
    assert_eq!(
        keyboard.added_layouts(),
        layouts(&["Español", "Norsk", "Polski"])
    );
}

#[test]
fn adding_an_unknown_layout_fails_without_mutation() {
    let mut keyboard = english_and_german_of_three();
    let before = keyboard.clone();
    let unknown = layout("Unknown");

    assert_eq!(
        keyboard.add_layout(unknown.clone()),
        Err(LayoutError::LayoutNotOffered(unknown))
    );
    assert_eq!(keyboard, before);
}

#[test]
fn adding_a_duplicate_layout_fails_without_mutation() {
    let mut keyboard = english_and_german_of_three();
    let before = keyboard.clone();
    let german = layout("Deutsch");

    assert_eq!(
        keyboard.add_layout(german.clone()),
        Err(LayoutError::LayoutAlreadyAdded(german))
    );
    assert_eq!(keyboard, before);
}

#[test]
fn removing_a_nonpreferred_layout_preserves_the_other_layouts() {
    let mut keyboard = english_and_german_of_three();

    assert!(keyboard.remove_layout(&layout("Deutsch")).is_ok());
    assert_eq!(keyboard.added_layouts(), layouts(&["English"]));
    assert_eq!(keyboard.preferred_layout(), &layout("English"));
    assert_eq!(
        keyboard.offered_layouts(),
        layouts(&["English", "Deutsch", "Français"])
    );
}

#[test]
fn removing_the_preferred_layout_fails_without_mutation() {
    let mut keyboard = english_and_german_of_three();
    let before = keyboard.clone();
    let preferred = layout("English");

    assert_eq!(
        keyboard.remove_layout(&preferred),
        Err(LayoutError::PreferredLayoutRemoval(preferred))
    );
    assert_eq!(keyboard, before);
}

#[test]
fn removing_an_unadded_layout_fails_without_mutation() {
    let mut keyboard = english_and_german_of_three();
    let before = keyboard.clone();

    for unadded in [layout("Français"), layout("Unknown")] {
        assert_eq!(
            keyboard.remove_layout(&unadded),
            Err(LayoutError::LayoutNotAdded(unadded))
        );
        assert_eq!(keyboard, before);
    }
}

#[test]
fn preferring_an_unadded_layout_fails_without_mutation() {
    let mut keyboard = english_and_german_of_three();
    let before = keyboard.clone();
    let unadded = layout("Français");

    assert_eq!(
        keyboard.prefer_layout(unadded.clone()),
        Err(LayoutError::LayoutNotAdded(unadded))
    );
    assert_eq!(keyboard, before);
}
