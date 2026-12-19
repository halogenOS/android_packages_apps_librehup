// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_settings_core::{
    DisplayChange, DisplayChoice, DisplaySetting, KeyboardChange, KeyboardPosition, Settings,
    SettingsChange,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ChoiceSetting {
    Display(DisplaySetting),
    KeyboardPosition,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ChoiceOption {
    Display(DisplayChoice),
    KeyboardPosition(KeyboardPosition),
}

impl ChoiceSetting {
    pub(crate) fn options(self) -> Vec<ChoiceOption> {
        match self {
            Self::Display(setting) => (setting.values().into_iter())
                .map(ChoiceOption::Display)
                .collect(),
            Self::KeyboardPosition => (KeyboardPosition::ranked().into_iter())
                .map(ChoiceOption::KeyboardPosition)
                .collect(),
        }
    }

    pub(crate) fn chosen(self, settings: &Settings) -> ChoiceOption {
        match self {
            Self::Display(setting) => ChoiceOption::Display(settings.display().value_of(setting)),
            Self::KeyboardPosition => {
                ChoiceOption::KeyboardPosition(settings.keyboard().keyboard_position())
            }
        }
    }
}

impl ChoiceOption {
    pub(crate) const fn change(self) -> SettingsChange {
        match self {
            Self::Display(choice) => SettingsChange::Display(DisplayChange::Choice(choice)),
            Self::KeyboardPosition(position) => {
                SettingsChange::Keyboard(KeyboardChange::Position(position))
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SwitchSetting {
    ThemedIcons,
    HomeAppShown,
    AutomaticCapitals,
    KeyPreview,
}
