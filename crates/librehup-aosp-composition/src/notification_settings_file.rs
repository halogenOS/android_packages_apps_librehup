// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::io;

use librehup_settings_core::{NotificationContentMode, NotificationSettings};
use serde::{Deserialize, Serialize};

use crate::file_keeper::Saver;
use crate::private_file::PrivateFile;
#[cfg(target_os = "android")]
use crate::storage::StorageError;

#[cfg(test)]
mod tests;

const ENABLED_KEY: &str = "enabled";
const CONTENT_MODE_KEY: &str = "content-mode";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct VersionedNotificationSettings {
    pub(crate) revision: u64,
    pub(crate) settings: NotificationSettings,
}

#[derive(Debug)]
pub(crate) struct VersionedNotificationSettingsFailure {
    pub(crate) revision: Option<u64>,
    pub(crate) failure: NotificationSettingsFailure,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SaveAck {
    Superseded,
    Synced(NotificationSettings),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SaveFailureOutcome {
    Stale,
    RolledBack(NotificationSettings),
    KeptStricter(NotificationSettings),
}

pub(crate) struct NotificationSettingsTracker {
    latest_revision: u64,
    confirmed_revision: u64,
    confirmed: NotificationSettings,
    current: NotificationSettings,
}

impl NotificationSettingsTracker {
    pub(crate) const fn new(settings: NotificationSettings) -> Self {
        Self {
            latest_revision: 0,
            confirmed_revision: 0,
            confirmed: settings,
            current: settings,
        }
    }

    pub(crate) const fn current(&self) -> NotificationSettings {
        self.current
    }

    pub(crate) const fn current_version(&self) -> VersionedNotificationSettings {
        VersionedNotificationSettings {
            revision: self.latest_revision,
            settings: self.current,
        }
    }

    pub(crate) fn stage(
        &mut self,
        settings: NotificationSettings,
    ) -> VersionedNotificationSettings {
        self.latest_revision = self.latest_revision.wrapping_add(1);
        self.current = settings;
        VersionedNotificationSettings {
            revision: self.latest_revision,
            settings: self.current,
        }
    }

    pub(crate) fn on_saved(&mut self, revision: u64, settings: NotificationSettings) -> SaveAck {
        if revision >= self.confirmed_revision {
            self.confirmed_revision = revision;
            self.confirmed = settings;
        }
        if revision == self.latest_revision {
            SaveAck::Synced(settings)
        } else {
            SaveAck::Superseded
        }
    }

    pub(crate) fn on_save_failed(&mut self, revision: Option<u64>) -> SaveFailureOutcome {
        let is_latest = revision.is_none_or(|rev| rev == self.latest_revision);
        if !is_latest {
            return SaveFailureOutcome::Stale;
        }
        let kept = self.confirmed.strictest(self.current);
        let kept_stricter = kept == self.current && kept != self.confirmed;
        self.current = kept;
        self.confirmed = kept;
        if kept_stricter {
            SaveFailureOutcome::KeptStricter(kept)
        } else {
            SaveFailureOutcome::RolledBack(kept)
        }
    }
}

pub(crate) struct NotificationSettingsFile(PrivateFile);

pub(crate) struct LoadedNotificationSettings {
    pub(crate) settings: NotificationSettings,
    pub(crate) failure: Option<NotificationSettingsFailure>,
    pub(crate) saver: NotificationSettingsSaver,
}

impl NotificationSettingsFile {
    #[cfg(target_os = "android")]
    pub(crate) fn locate() -> Result<Self, StorageError> {
        PrivateFile::named("notifications").map(Self)
    }

    pub(crate) fn load(self) -> LoadedNotificationSettings {
        let mut table = match self.0.read() {
            Ok(Some(text)) => match toml::from_str::<toml::Table>(&text) {
                Ok(table) => table,
                Err(error) => {
                    return Self::unread(self.0, NotificationSettingsFailure::Malformed(error));
                }
            },
            Ok(None) => toml::Table::new(),
            Err(error) => {
                return Self::unread(self.0, NotificationSettingsFailure::Read(error));
            }
        };
        let enabled = match table.remove(ENABLED_KEY) {
            None => false,
            Some(toml::Value::Boolean(value)) => value,
            Some(_) => {
                return Self::unread(self.0, NotificationSettingsFailure::InvalidEnabledField);
            }
        };
        let content_mode = match table.remove(CONTENT_MODE_KEY) {
            None => NotificationContentMode::AppOnly,
            Some(value) => match value.try_into::<StoredContentMode>() {
                Ok(mode) => NotificationContentMode::from(mode),
                Err(error) => {
                    return Self::unread(
                        self.0,
                        NotificationSettingsFailure::InvalidContentModeField(error),
                    );
                }
            },
        };
        LoadedNotificationSettings {
            settings: NotificationSettings::new(enabled, content_mode),
            failure: None,
            saver: NotificationSettingsSaver {
                file: self.0,
                state: SavedState::Writable {
                    extra_fields: table,
                },
                on_saved: None,
            },
        }
    }

    fn unread(
        file: PrivateFile,
        failure: NotificationSettingsFailure,
    ) -> LoadedNotificationSettings {
        LoadedNotificationSettings {
            settings: NotificationSettings::default(),
            failure: Some(failure),
            saver: NotificationSettingsSaver {
                file,
                state: SavedState::Unread,
                on_saved: None,
            },
        }
    }
}

enum SavedState {
    Unread,
    Writable { extra_fields: toml::Table },
}

pub(crate) struct NotificationSettingsSaver {
    file: PrivateFile,
    state: SavedState,
    on_saved: Option<Box<dyn Fn(u64, NotificationSettings) + Send>>,
}

impl NotificationSettingsSaver {
    pub(crate) const fn is_writable(&self) -> bool {
        matches!(self.state, SavedState::Writable { .. })
    }

    pub(crate) fn with_on_saved(
        mut self,
        callback: impl Fn(u64, NotificationSettings) + Send + 'static,
    ) -> Self {
        self.on_saved = Some(Box::new(callback));
        self
    }
}

impl Saver for NotificationSettingsSaver {
    type Value = VersionedNotificationSettings;
    type Failure = VersionedNotificationSettingsFailure;

    fn save(
        &mut self,
        value: &VersionedNotificationSettings,
    ) -> Result<(), VersionedNotificationSettingsFailure> {
        let revision = value.revision;
        let settings = value.settings;
        let fail = |failure| VersionedNotificationSettingsFailure {
            revision: Some(revision),
            failure,
        };
        let SavedState::Writable { extra_fields } = &self.state else {
            return Err(fail(NotificationSettingsFailure::SaveRefused));
        };
        if settings == NotificationSettings::default() && extra_fields.is_empty() {
            self.file
                .remove()
                .map_err(|error| fail(NotificationSettingsFailure::Write(error)))?;
        } else {
            let mut table = extra_fields.clone();
            drop(table.insert(
                ENABLED_KEY.to_owned(),
                toml::Value::Boolean(settings.enabled),
            ));
            let encoded_mode =
                toml::Value::try_from(StoredContentMode::from(settings.content_mode))
                    .map_err(|error| fail(NotificationSettingsFailure::Encode(error)))?;
            drop(table.insert(CONTENT_MODE_KEY.to_owned(), encoded_mode));
            let text = toml::to_string(&table)
                .map_err(|error| fail(NotificationSettingsFailure::Encode(error)))?;
            self.file
                .replace(&text)
                .map_err(|error| fail(NotificationSettingsFailure::Write(error)))?;
        }
        if let Some(on_saved) = &self.on_saved {
            on_saved(revision, settings);
        }
        Ok(())
    }

    fn stopped() -> VersionedNotificationSettingsFailure {
        VersionedNotificationSettingsFailure {
            revision: None,
            failure: NotificationSettingsFailure::SavingStopped,
        }
    }
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
enum StoredContentMode {
    AppOnly,
    FullContent,
}

impl From<StoredContentMode> for NotificationContentMode {
    fn from(mode: StoredContentMode) -> Self {
        match mode {
            StoredContentMode::AppOnly => Self::AppOnly,
            StoredContentMode::FullContent => Self::FullContent,
        }
    }
}

impl From<NotificationContentMode> for StoredContentMode {
    fn from(mode: NotificationContentMode) -> Self {
        match mode {
            NotificationContentMode::AppOnly => Self::AppOnly,
            NotificationContentMode::FullContent => Self::FullContent,
        }
    }
}

#[derive(Debug)]
pub enum NotificationSettingsFailure {
    Read(io::Error),
    Malformed(toml::de::Error),
    InvalidEnabledField,
    InvalidContentModeField(toml::de::Error),
    Encode(toml::ser::Error),
    Write(io::Error),
    SaveRefused,
    SavingStopped,
}

impl NotificationSettingsFailure {
    #[must_use]
    pub const fn is_load_failure(&self) -> bool {
        matches!(
            self,
            Self::Read(_)
                | Self::Malformed(_)
                | Self::InvalidEnabledField
                | Self::InvalidContentModeField(_)
        )
    }
}

impl Display for NotificationSettingsFailure {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Read(_) => "Failed to read saved notification settings",
            Self::Malformed(_) => "Saved notification settings file is invalid",
            Self::InvalidEnabledField => "Saved notification enabled field must be a boolean",
            Self::InvalidContentModeField(_) => "Saved notification content mode is unrecognized",
            Self::Encode(_) => "Failed to encode notification settings",
            Self::Write(_) => "Failed to save notification settings",
            Self::SaveRefused => {
                "Cannot save notification settings without replacing the file that could not be read"
            }
            Self::SavingStopped => "Saving notification settings stopped",
        })
    }
}

impl StdError for NotificationSettingsFailure {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Read(error) | Self::Write(error) => Some(error),
            Self::Malformed(error) | Self::InvalidContentModeField(error) => Some(error),
            Self::Encode(error) => Some(error),
            Self::InvalidEnabledField | Self::SaveRefused | Self::SavingStopped => None,
        }
    }
}
