// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::io;

use librehup_settings_core::ConnectionSecuritySettings;

use crate::file_keeper::Saver;
use crate::private_file::PrivateFile;
#[cfg(target_os = "android")]
use crate::storage::StorageError;

#[cfg(test)]
mod tests;

const REQUIRE_UNLOCK_KEY: &str = "require-unlock";
const RELOCK_WHEN_SET_DOWN_KEY: &str = "relock-when-set-down";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct VersionedSecuritySettings {
    pub(crate) revision: u64,
    pub(crate) settings: ConnectionSecuritySettings,
}

#[derive(Debug)]
pub(crate) struct VersionedSecuritySettingsFailure {
    pub(crate) revision: Option<u64>,
    pub(crate) failure: SecuritySettingsFailure,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SaveAck {
    Superseded,
    Synced(ConnectionSecuritySettings),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SaveFailureOutcome {
    Stale,
    RolledBack(ConnectionSecuritySettings),
    KeptStricter(ConnectionSecuritySettings),
}

pub(crate) struct SecuritySettingsTracker {
    latest_revision: u64,
    confirmed_revision: u64,
    confirmed: ConnectionSecuritySettings,
    current: ConnectionSecuritySettings,
}

impl SecuritySettingsTracker {
    pub(crate) const fn new(settings: ConnectionSecuritySettings) -> Self {
        Self {
            latest_revision: 0,
            confirmed_revision: 0,
            confirmed: settings,
            current: settings,
        }
    }

    pub(crate) const fn current(&self) -> ConnectionSecuritySettings {
        self.current
    }

    pub(crate) const fn current_version(&self) -> VersionedSecuritySettings {
        VersionedSecuritySettings {
            revision: self.latest_revision,
            settings: self.current,
        }
    }

    pub(crate) fn stage(
        &mut self,
        settings: ConnectionSecuritySettings,
    ) -> VersionedSecuritySettings {
        self.latest_revision = self.latest_revision.wrapping_add(1);
        self.current = settings;
        VersionedSecuritySettings {
            revision: self.latest_revision,
            settings: self.current,
        }
    }

    pub(crate) fn on_saved(
        &mut self,
        revision: u64,
        settings: ConnectionSecuritySettings,
    ) -> SaveAck {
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
        let kept_stricter = kept != self.confirmed;
        self.current = kept;
        self.confirmed = kept;
        if kept_stricter {
            SaveFailureOutcome::KeptStricter(kept)
        } else {
            SaveFailureOutcome::RolledBack(kept)
        }
    }
}

pub(crate) struct SecuritySettingsFile(PrivateFile);

pub(crate) struct LoadedSecuritySettings {
    pub(crate) settings: ConnectionSecuritySettings,
    pub(crate) failure: Option<SecuritySettingsFailure>,
    pub(crate) saver: SecuritySettingsSaver,
}

impl SecuritySettingsFile {
    #[cfg(target_os = "android")]
    pub(crate) fn locate() -> Result<Self, StorageError> {
        PrivateFile::named("security").map(Self)
    }

    pub(crate) fn load(self) -> LoadedSecuritySettings {
        let mut table = match self.0.read() {
            Ok(Some(text)) => match toml::from_str::<toml::Table>(&text) {
                Ok(table) => table,
                Err(error) => {
                    return Self::unread(self.0, SecuritySettingsFailure::Malformed(error));
                }
            },
            Ok(None) => toml::Table::new(),
            Err(error) => {
                return Self::unread(self.0, SecuritySettingsFailure::Read(error));
            }
        };
        let defaults = ConnectionSecuritySettings::default();
        let require_unlock = match table.remove(REQUIRE_UNLOCK_KEY) {
            None => defaults.require_unlock,
            Some(toml::Value::Boolean(value)) => value,
            Some(_) => {
                return Self::unread(self.0, SecuritySettingsFailure::InvalidRequireUnlockField);
            }
        };
        let relock_when_set_down = match table.remove(RELOCK_WHEN_SET_DOWN_KEY) {
            None => defaults.relock_when_set_down,
            Some(toml::Value::Boolean(value)) => value,
            Some(_) => {
                return Self::unread(
                    self.0,
                    SecuritySettingsFailure::InvalidRelockWhenSetDownField,
                );
            }
        };
        LoadedSecuritySettings {
            settings: ConnectionSecuritySettings::new(require_unlock, relock_when_set_down),
            failure: None,
            saver: SecuritySettingsSaver {
                file: self.0,
                state: SavedState::Writable {
                    extra_fields: table,
                },
                on_saved: None,
            },
        }
    }

    fn unread(file: PrivateFile, failure: SecuritySettingsFailure) -> LoadedSecuritySettings {
        LoadedSecuritySettings {
            settings: ConnectionSecuritySettings::FAIL_CLOSED,
            failure: Some(failure),
            saver: SecuritySettingsSaver {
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

pub(crate) struct SecuritySettingsSaver {
    file: PrivateFile,
    state: SavedState,
    on_saved: Option<Box<dyn Fn(u64, ConnectionSecuritySettings) + Send>>,
}

impl SecuritySettingsSaver {
    pub(crate) const fn is_writable(&self) -> bool {
        matches!(self.state, SavedState::Writable { .. })
    }

    pub(crate) fn with_on_saved(
        mut self,
        callback: impl Fn(u64, ConnectionSecuritySettings) + Send + 'static,
    ) -> Self {
        self.on_saved = Some(Box::new(callback));
        self
    }
}

impl Saver for SecuritySettingsSaver {
    type Value = VersionedSecuritySettings;
    type Failure = VersionedSecuritySettingsFailure;

    fn save(
        &mut self,
        value: &VersionedSecuritySettings,
    ) -> Result<(), VersionedSecuritySettingsFailure> {
        let revision = value.revision;
        let settings = value.settings;
        let fail = |failure| VersionedSecuritySettingsFailure {
            revision: Some(revision),
            failure,
        };
        let SavedState::Writable { extra_fields } = &self.state else {
            return Err(fail(SecuritySettingsFailure::SaveRefused));
        };
        if settings == ConnectionSecuritySettings::default() && extra_fields.is_empty() {
            self.file
                .remove()
                .map_err(|error| fail(SecuritySettingsFailure::Write(error)))?;
        } else {
            let mut table = extra_fields.clone();
            drop(table.insert(
                REQUIRE_UNLOCK_KEY.to_owned(),
                toml::Value::Boolean(settings.require_unlock),
            ));
            drop(table.insert(
                RELOCK_WHEN_SET_DOWN_KEY.to_owned(),
                toml::Value::Boolean(settings.relock_when_set_down),
            ));
            let text = toml::to_string(&table)
                .map_err(|error| fail(SecuritySettingsFailure::Encode(error)))?;
            self.file
                .replace(&text)
                .map_err(|error| fail(SecuritySettingsFailure::Write(error)))?;
        }
        if let Some(on_saved) = &self.on_saved {
            on_saved(revision, settings);
        }
        Ok(())
    }

    fn stopped() -> VersionedSecuritySettingsFailure {
        VersionedSecuritySettingsFailure {
            revision: None,
            failure: SecuritySettingsFailure::SavingStopped,
        }
    }
}

#[derive(Debug)]
pub enum SecuritySettingsFailure {
    Read(io::Error),
    Malformed(toml::de::Error),
    InvalidRequireUnlockField,
    InvalidRelockWhenSetDownField,
    Encode(toml::ser::Error),
    Write(io::Error),
    SaveRefused,
    SavingStopped,
}

impl SecuritySettingsFailure {
    #[must_use]
    pub const fn is_load_failure(&self) -> bool {
        matches!(
            self,
            Self::Read(_)
                | Self::Malformed(_)
                | Self::InvalidRequireUnlockField
                | Self::InvalidRelockWhenSetDownField
        )
    }
}

impl Display for SecuritySettingsFailure {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Read(_) => "Failed to read saved connection security settings",
            Self::Malformed(_) => "Saved connection security settings file is invalid",
            Self::InvalidRequireUnlockField => {
                "Saved connection security require-unlock field must be a boolean"
            }
            Self::InvalidRelockWhenSetDownField => {
                "Saved connection security relock-when-set-down field must be a boolean"
            }
            Self::Encode(_) => "Failed to encode connection security settings",
            Self::Write(_) => "Failed to save connection security settings",
            Self::SaveRefused => {
                "Cannot save connection security settings without replacing the file that could not be read"
            }
            Self::SavingStopped => "Saving connection security settings stopped",
        })
    }
}

impl StdError for SecuritySettingsFailure {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Read(error) | Self::Write(error) => Some(error),
            Self::Malformed(error) => Some(error),
            Self::Encode(error) => Some(error),
            Self::InvalidRequireUnlockField
            | Self::InvalidRelockWhenSetDownField
            | Self::SaveRefused
            | Self::SavingStopped => None,
        }
    }
}
