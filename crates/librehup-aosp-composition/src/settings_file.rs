// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::io;

use librehup_settings_core::{
    AppearanceMode, ClockFormat, DisplaySettings, DriverSide, KeyboardLayout, KeyboardPosition,
    KeyboardSettings, LayoutError, RememberedDisplay, RememberedKeyboard, RestoredKeyboard,
    Settings, TaskbarEdge,
};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::file_keeper::Saver;
use crate::private_file::PrivateFile;
#[cfg(target_os = "android")]
use crate::storage::StorageError;

#[cfg(test)]
mod tests;

pub(crate) struct SettingsFile(PrivateFile);

pub(crate) struct LoadedSettings {
    pub(crate) settings: Settings,
    pub(crate) failures: Vec<SettingsFailure>,
    pub(crate) saver: SettingsSaver,
}

impl SettingsFile {
    #[cfg(target_os = "android")]
    pub(crate) fn locate() -> Result<Self, StorageError> {
        PrivateFile::named("settings").map(Self::new)
    }

    pub(crate) const fn new(file: PrivateFile) -> Self {
        Self(file)
    }

    pub(crate) fn load(self, offered: Vec<KeyboardLayout>) -> Result<LoadedSettings, LayoutError> {
        let mut failures = Vec::new();
        let read = read_table(&self.0, &mut failures);
        let empty = toml::Table::new();
        let mut values = StoredValues {
            table: read.as_ref().unwrap_or(&empty),
            failures: &mut failures,
        };
        let display = values.display();
        let layout_entries: Vec<toml::Value> =
            (values.value(SettingKey::KeyboardLayouts)).unwrap_or_default();
        let keyboard = values.keyboard(&layout_entries);
        let RestoredKeyboard {
            settings: keyboard,
            unoffered_layouts,
        } = KeyboardSettings::restored(offered, keyboard)?;
        failures.extend((unoffered_layouts.into_iter()).map(SettingsFailure::LayoutNotOffered));
        let unadded_layout_entries = (layout_entries.into_iter())
            .filter(|entry| !names_added_layout(entry, &keyboard))
            .collect();
        let settings = Settings::new(DisplaySettings::restored(display), keyboard);
        let saved = read.map(|table| SavedFile {
            table,
            settings: settings.clone(),
            unadded_layout_entries,
        });
        Ok(LoadedSettings {
            settings,
            failures,
            saver: SettingsSaver {
                file: self.0,
                saved,
            },
        })
    }
}

pub(crate) struct SettingsSaver {
    file: PrivateFile,
    saved: Result<SavedFile, UnreadSettingsFile>,
}

impl Saver for SettingsSaver {
    type Value = Settings;
    type Failure = SettingsFailure;

    fn save(&mut self, settings: &Settings) -> Result<(), SettingsFailure> {
        let saved = match &mut self.saved {
            Ok(saved) => saved,
            Err(unread) => return Err(SettingsFailure::SaveRefused(*unread)),
        };
        let table = saved.table_with(settings)?;
        let text = toml::to_string(&table).map_err(|error| SettingsFailure::Encode {
            key: None,
            cause: TomlError(TomlCause::Encode(error)),
        })?;
        self.file.replace(&text).map_err(SettingsFailure::Write)?;
        saved.table = table;
        saved.settings = settings.clone();
        Ok(())
    }

    fn stopped() -> SettingsFailure {
        SettingsFailure::SavingStopped
    }
}

struct SavedFile {
    table: toml::Table,
    settings: Settings,
    unadded_layout_entries: Vec<toml::Value>,
}

impl SavedFile {
    fn table_with(&self, settings: &Settings) -> Result<toml::Table, SettingsFailure> {
        let mut changed = Vec::new();
        for key in SettingKey::ALL {
            let value = self.value(key, settings)?;
            if value != self.value(key, &self.settings)? {
                changed.push((key.name().to_owned(), value));
            }
        }
        let mut table = self.table.clone();
        table.extend(changed);
        Ok(table)
    }

    fn value(&self, key: SettingKey, settings: &Settings) -> Result<toml::Value, SettingsFailure> {
        let (display, keyboard) = (settings.display(), settings.keyboard());
        let value = match key {
            SettingKey::TaskbarEdge => {
                toml::Value::try_from(StoredTaskbarEdge::from(display.taskbar_edge()))
            }
            SettingKey::DriverSide => {
                toml::Value::try_from(StoredDriverSide::from(display.driver_side()))
            }
            SettingKey::ClockFormat => {
                toml::Value::try_from(StoredClockFormat::from(display.clock_format()))
            }
            SettingKey::AppearanceMode => {
                toml::Value::try_from(StoredAppearanceMode::from(display.appearance_mode()))
            }
            SettingKey::ThemedIcons => Ok(toml::Value::from(display.themed_icons())),
            SettingKey::AutomaticCapitals => Ok(toml::Value::from(keyboard.automatic_capitals())),
            SettingKey::KeyPreview => Ok(toml::Value::from(keyboard.key_preview())),
            SettingKey::KeyboardPosition => {
                toml::Value::try_from(StoredKeyboardPosition::from(keyboard.keyboard_position()))
            }
            SettingKey::KeyboardLayouts => Ok(toml::Value::Array(
                (keyboard.added_layouts().iter())
                    .map(|layout| toml::Value::from(layout.as_str()))
                    .chain(self.unadded_layout_entries.iter().cloned())
                    .collect(),
            )),
            SettingKey::PreferredKeyboardLayout => {
                Ok(toml::Value::from(keyboard.preferred_layout().as_str()))
            }
        };
        value.map_err(|error| SettingsFailure::Encode {
            key: Some(key.name()),
            cause: TomlError(TomlCause::Encode(error)),
        })
    }
}

fn read_table(
    file: &PrivateFile,
    failures: &mut Vec<SettingsFailure>,
) -> Result<toml::Table, UnreadSettingsFile> {
    match file.read() {
        Ok(Some(text)) => match toml::from_str(&text) {
            Ok(table) => Ok(table),
            Err(error) => {
                failures.push(SettingsFailure::Malformed {
                    key: None,
                    cause: TomlError(TomlCause::Decode(error)),
                });
                Err(UnreadSettingsFile::NotToml)
            }
        },
        Ok(None) => Ok(toml::Table::new()),
        Err(error) => {
            failures.push(SettingsFailure::Read(error));
            Err(UnreadSettingsFile::ReadFailed)
        }
    }
}

fn names_added_layout(entry: &toml::Value, keyboard: &KeyboardSettings) -> bool {
    entry
        .as_str()
        .is_some_and(|name| (keyboard.added_layouts().iter()).any(|layout| layout.as_str() == name))
}

struct StoredValues<'a> {
    table: &'a toml::Table,
    failures: &'a mut Vec<SettingsFailure>,
}

impl StoredValues<'_> {
    fn display(&mut self) -> RememberedDisplay {
        RememberedDisplay {
            taskbar_edge: (self.value::<StoredTaskbarEdge>(SettingKey::TaskbarEdge))
                .map(Into::into),
            driver_side: (self.value::<StoredDriverSide>(SettingKey::DriverSide)).map(Into::into),
            clock_format: (self.value::<StoredClockFormat>(SettingKey::ClockFormat))
                .map(Into::into),
            appearance_mode: (self.value::<StoredAppearanceMode>(SettingKey::AppearanceMode))
                .map(Into::into),
            themed_icons: self.value(SettingKey::ThemedIcons),
        }
    }

    fn keyboard(&mut self, layout_entries: &[toml::Value]) -> RememberedKeyboard {
        let added_layouts = (layout_entries.iter())
            .filter_map(|entry| self.decoded::<String>(SettingKey::KeyboardLayouts, entry.clone()))
            .map(KeyboardLayout::new)
            .collect();
        RememberedKeyboard {
            automatic_capitals: self.value(SettingKey::AutomaticCapitals),
            key_preview: self.value(SettingKey::KeyPreview),
            position: (self.value::<StoredKeyboardPosition>(SettingKey::KeyboardPosition))
                .map(Into::into),
            added_layouts,
            preferred_layout: (self.value::<String>(SettingKey::PreferredKeyboardLayout))
                .map(KeyboardLayout::new),
        }
    }

    fn value<T: DeserializeOwned>(&mut self, key: SettingKey) -> Option<T> {
        let value = self.table.get(key.name())?.clone();
        self.decoded(key, value)
    }

    fn decoded<T: DeserializeOwned>(&mut self, key: SettingKey, value: toml::Value) -> Option<T> {
        match value.try_into() {
            Ok(decoded) => Some(decoded),
            Err(error) => {
                self.failures.push(SettingsFailure::Malformed {
                    key: Some(key.name()),
                    cause: TomlError(TomlCause::Decode(error)),
                });
                None
            }
        }
    }
}

#[derive(Clone, Copy)]
enum SettingKey {
    TaskbarEdge,
    DriverSide,
    ClockFormat,
    AppearanceMode,
    ThemedIcons,
    AutomaticCapitals,
    KeyPreview,
    KeyboardPosition,
    KeyboardLayouts,
    PreferredKeyboardLayout,
}

impl SettingKey {
    const ALL: [Self; 10] = [
        Self::TaskbarEdge,
        Self::DriverSide,
        Self::ClockFormat,
        Self::AppearanceMode,
        Self::ThemedIcons,
        Self::AutomaticCapitals,
        Self::KeyPreview,
        Self::KeyboardPosition,
        Self::KeyboardLayouts,
        Self::PreferredKeyboardLayout,
    ];

    const fn name(self) -> &'static str {
        match self {
            Self::TaskbarEdge => "taskbar-edge",
            Self::DriverSide => "driver-side",
            Self::ClockFormat => "clock-format",
            Self::AppearanceMode => "appearance-mode",
            Self::ThemedIcons => "themed-icons",
            Self::AutomaticCapitals => "automatic-capitals",
            Self::KeyPreview => "key-preview",
            Self::KeyboardPosition => "keyboard-position",
            Self::KeyboardLayouts => "keyboard-layouts",
            Self::PreferredKeyboardLayout => "preferred-keyboard-layout",
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
enum StoredTaskbarEdge {
    Bottom,
    Side,
}

impl From<TaskbarEdge> for StoredTaskbarEdge {
    fn from(edge: TaskbarEdge) -> Self {
        match edge {
            TaskbarEdge::Bottom => Self::Bottom,
            TaskbarEdge::Side => Self::Side,
        }
    }
}

impl From<StoredTaskbarEdge> for TaskbarEdge {
    fn from(stored: StoredTaskbarEdge) -> Self {
        match stored {
            StoredTaskbarEdge::Bottom => Self::Bottom,
            StoredTaskbarEdge::Side => Self::Side,
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
enum StoredDriverSide {
    Automatic,
    Left,
    Right,
}

impl From<DriverSide> for StoredDriverSide {
    fn from(side: DriverSide) -> Self {
        match side {
            DriverSide::Automatic => Self::Automatic,
            DriverSide::Left => Self::Left,
            DriverSide::Right => Self::Right,
        }
    }
}

impl From<StoredDriverSide> for DriverSide {
    fn from(stored: StoredDriverSide) -> Self {
        match stored {
            StoredDriverSide::Automatic => Self::Automatic,
            StoredDriverSide::Left => Self::Left,
            StoredDriverSide::Right => Self::Right,
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
enum StoredClockFormat {
    Automatic,
    TwelveHour,
    TwentyFourHour,
}

impl From<ClockFormat> for StoredClockFormat {
    fn from(format: ClockFormat) -> Self {
        match format {
            ClockFormat::Automatic => Self::Automatic,
            ClockFormat::TwelveHour => Self::TwelveHour,
            ClockFormat::TwentyFourHour => Self::TwentyFourHour,
        }
    }
}

impl From<StoredClockFormat> for ClockFormat {
    fn from(stored: StoredClockFormat) -> Self {
        match stored {
            StoredClockFormat::Automatic => Self::Automatic,
            StoredClockFormat::TwelveHour => Self::TwelveHour,
            StoredClockFormat::TwentyFourHour => Self::TwentyFourHour,
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
enum StoredAppearanceMode {
    Automatic,
    Light,
    Dark,
}

impl From<AppearanceMode> for StoredAppearanceMode {
    fn from(mode: AppearanceMode) -> Self {
        match mode {
            AppearanceMode::Automatic => Self::Automatic,
            AppearanceMode::Light => Self::Light,
            AppearanceMode::Dark => Self::Dark,
        }
    }
}

impl From<StoredAppearanceMode> for AppearanceMode {
    fn from(stored: StoredAppearanceMode) -> Self {
        match stored {
            StoredAppearanceMode::Automatic => Self::Automatic,
            StoredAppearanceMode::Light => Self::Light,
            StoredAppearanceMode::Dark => Self::Dark,
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
enum StoredKeyboardPosition {
    DriverSide,
    FullWidth,
}

impl From<KeyboardPosition> for StoredKeyboardPosition {
    fn from(position: KeyboardPosition) -> Self {
        match position {
            KeyboardPosition::DriverSide => Self::DriverSide,
            KeyboardPosition::FullWidth => Self::FullWidth,
        }
    }
}

impl From<StoredKeyboardPosition> for KeyboardPosition {
    fn from(stored: StoredKeyboardPosition) -> Self {
        match stored {
            StoredKeyboardPosition::DriverSide => Self::DriverSide,
            StoredKeyboardPosition::FullWidth => Self::FullWidth,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UnreadSettingsFile {
    ReadFailed,
    NotToml,
}

#[derive(Debug)]
pub enum SettingsFailure {
    Read(io::Error),
    Malformed {
        key: Option<&'static str>,
        cause: TomlError,
    },
    LayoutNotOffered(KeyboardLayout),
    Encode {
        key: Option<&'static str>,
        cause: TomlError,
    },
    Write(io::Error),
    SaveRefused(UnreadSettingsFile),
    SavingStopped,
}

impl Display for SettingsFailure {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Read(_) => formatter.write_str("cannot read the saved settings"),
            Self::Malformed { key: None, .. } => {
                formatter.write_str("cannot read the saved settings as TOML")
            }
            Self::Malformed { key: Some(key), .. } => {
                write!(formatter, "cannot read the saved setting '{key}'")
            }
            Self::LayoutNotOffered(layout) => write!(
                formatter,
                "cannot restore the saved keyboard layout '{}' since it is no longer offered",
                layout.as_str()
            ),
            Self::Encode { key: None, .. } => formatter.write_str("cannot encode the settings"),
            Self::Encode { key: Some(key), .. } => {
                write!(formatter, "cannot encode the setting '{key}'")
            }
            Self::Write(_) => formatter.write_str("cannot save the settings"),
            Self::SaveRefused(UnreadSettingsFile::ReadFailed) => formatter.write_str(
                "cannot save the settings without replacing the saved settings that could not \
                 be read",
            ),
            Self::SaveRefused(UnreadSettingsFile::NotToml) => formatter.write_str(
                "cannot save the settings without replacing the saved settings that are not \
                 TOML",
            ),
            Self::SavingStopped => {
                formatter.write_str("cannot save the settings since their saving stopped")
            }
        }
    }
}

impl StdError for SettingsFailure {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Read(error) | Self::Write(error) => Some(error),
            Self::Malformed { cause, .. } | Self::Encode { cause, .. } => Some(cause),
            Self::LayoutNotOffered(_) | Self::SaveRefused(_) | Self::SavingStopped => None,
        }
    }
}

#[derive(Debug)]
pub struct TomlError(TomlCause);

#[derive(Debug)]
enum TomlCause {
    Decode(toml::de::Error),
    Encode(toml::ser::Error),
}

impl Display for TomlError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match &self.0 {
            TomlCause::Decode(error) => error.fmt(formatter),
            TomlCause::Encode(error) => error.fmt(formatter),
        }
    }
}

impl StdError for TomlError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match &self.0 {
            TomlCause::Decode(error) => error.source(),
            TomlCause::Encode(error) => error.source(),
        }
    }
}
