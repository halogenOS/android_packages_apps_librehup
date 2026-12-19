// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_settings_core::{DisplaySettings, ThemedIconsReport};

fn switched(on: bool) -> DisplaySettings {
    let mut settings = DisplaySettings::default();
    settings.set_themed_icons(on);
    settings
}

#[test]
fn the_answer_of_the_launcher_decides_over_the_switch_of_librehup() {
    for switch in [true, false] {
        for themed in [true, false] {
            let report = ThemedIconsReport::Launcher { themed };
            assert_eq!(report.icons_themed(&switched(switch)), themed);
        }
    }
}

#[test]
fn the_switch_of_librehup_decides_while_the_launcher_does_not_answer() {
    for switch in [true, false] {
        assert_eq!(
            ThemedIconsReport::NoAnswer.icons_themed(&switched(switch)),
            switch
        );
    }
}

#[test]
fn the_switch_row_applies_only_while_the_launcher_does_not_answer() {
    assert!(ThemedIconsReport::NoAnswer.switch_applies());
    assert!(!ThemedIconsReport::Launcher { themed: true }.switch_applies());
    assert!(!ThemedIconsReport::Launcher { themed: false }.switch_applies());
}

#[test]
fn nothing_is_answered_before_the_launcher_is_asked() {
    assert_eq!(ThemedIconsReport::default(), ThemedIconsReport::NoAnswer);
}
