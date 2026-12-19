// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::io;

use librehup_settings_core::{AppAccess, AppAccessKey, AppAccessPolicy};
use librehup_shell_model::ProviderId;
use serde::{Deserialize, Serialize};

use crate::file_keeper::Saver;
use crate::private_file::PrivateFile;
#[cfg(target_os = "android")]
use crate::storage::StorageError;

#[cfg(test)]
mod tests;

const RULE_KEY: &str = "rule";
const LOCK_ALL_KEY: &str = "lock-all";

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct VersionedAppAccess {
    pub(crate) revision: u64,
    pub(crate) policy: AppAccessPolicy,
}

#[derive(Debug)]
pub(crate) struct VersionedAppAccessFailure {
    pub(crate) revision: Option<u64>,
    pub(crate) failure: AppAccessFailure,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum SaveAck {
    Superseded,
    Synced(AppAccessPolicy),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum SaveFailureOutcome {
    Stale,
    RolledBack(AppAccessPolicy),
    KeptStricter(AppAccessPolicy),
}

pub(crate) struct AppAccessTracker {
    latest_revision: u64,
    confirmed_revision: u64,
    confirmed: AppAccessPolicy,
    current: AppAccessPolicy,
}

impl AppAccessTracker {
    pub(crate) fn new(policy: AppAccessPolicy) -> Self {
        Self {
            latest_revision: 0,
            confirmed_revision: 0,
            confirmed: policy.clone(),
            current: policy,
        }
    }

    pub(crate) const fn current(&self) -> &AppAccessPolicy {
        &self.current
    }

    pub(crate) fn current_version(&self) -> VersionedAppAccess {
        VersionedAppAccess {
            revision: self.latest_revision,
            policy: self.current.clone(),
        }
    }

    pub(crate) fn stage(&mut self, key: AppAccessKey, access: AppAccess) -> VersionedAppAccess {
        self.latest_revision = self.latest_revision.wrapping_add(1);
        self.current = self.current.with(key, access);
        VersionedAppAccess {
            revision: self.latest_revision,
            policy: self.current.clone(),
        }
    }

    pub(crate) fn stage_lock_all(&mut self, lock_all: bool) -> VersionedAppAccess {
        self.latest_revision = self.latest_revision.wrapping_add(1);
        self.current = self.current.with_lock_all(lock_all);
        VersionedAppAccess {
            revision: self.latest_revision,
            policy: self.current.clone(),
        }
    }

    pub(crate) fn on_saved(&mut self, revision: u64, policy: AppAccessPolicy) -> SaveAck {
        if revision >= self.confirmed_revision {
            self.confirmed_revision = revision;
            self.confirmed.clone_from(&policy);
        }
        if revision == self.latest_revision {
            SaveAck::Synced(policy)
        } else {
            SaveAck::Superseded
        }
    }

    pub(crate) fn on_save_failed(&mut self, revision: Option<u64>) -> SaveFailureOutcome {
        let is_latest = revision.is_none_or(|rev| rev == self.latest_revision);
        if !is_latest {
            return SaveFailureOutcome::Stale;
        }
        let kept = self.confirmed.strictest(&self.current);
        let kept_stricter = kept != self.confirmed;
        self.current.clone_from(&kept);
        self.confirmed.clone_from(&kept);
        if kept_stricter {
            SaveFailureOutcome::KeptStricter(kept)
        } else {
            SaveFailureOutcome::RolledBack(kept)
        }
    }
}

pub(crate) struct AppAccessFile(PrivateFile);

pub(crate) struct LoadedAppAccess {
    pub(crate) policy: AppAccessPolicy,
    pub(crate) failures: Vec<AppAccessFailure>,
    pub(crate) saver: AppAccessSaver,
}

impl AppAccessFile {
    #[cfg(target_os = "android")]
    pub(crate) fn locate() -> Result<Self, StorageError> {
        PrivateFile::named("app-access").map(Self)
    }

    pub(crate) fn load(self) -> LoadedAppAccess {
        let mut table = match self.0.read() {
            Ok(Some(text)) => match toml::from_str::<toml::Table>(&text) {
                Ok(table) => table,
                Err(error) => {
                    return Self::unread(self.0, AppAccessFailure::Malformed(error));
                }
            },
            Ok(None) => toml::Table::new(),
            Err(error) => return Self::unread(self.0, AppAccessFailure::Read(error)),
        };
        let mut failures = Vec::new();
        let (lock_all, lock_all_invalid) = match table.remove(LOCK_ALL_KEY) {
            None => (false, false),
            Some(toml::Value::Boolean(value)) => (value, false),
            Some(_) => {
                failures.push(AppAccessFailure::InvalidLockAllField);
                (true, true)
            }
        };
        let raw_rules = match table.remove(RULE_KEY) {
            None => Vec::new(),
            Some(toml::Value::Array(items)) => items,
            Some(_) => {
                failures.push(AppAccessFailure::InvalidRulesField);
                return LoadedAppAccess {
                    policy: AppAccessPolicy::new().with_lock_all(true),
                    failures,
                    saver: AppAccessSaver {
                        file: self.0,
                        state: SavedState::Unread,
                        on_saved: None,
                    },
                };
            }
        };
        let mut parsed_rules = Vec::new();
        let mut preserved_rules = Vec::new();
        for value in raw_rules {
            match value.clone().try_into::<StoredRule>() {
                Ok(rule) => parsed_rules.push(<(AppAccessKey, AppAccess)>::from(rule)),
                Err(error) => {
                    failures.push(AppAccessFailure::InvalidRule(error));
                    preserved_rules.push(value);
                }
            }
        }
        let state = if lock_all_invalid {
            SavedState::Unread
        } else {
            SavedState::Writable {
                extra_fields: table,
                preserved_rules,
            }
        };
        LoadedAppAccess {
            policy: AppAccessPolicy::from_parts(lock_all, parsed_rules),
            failures,
            saver: AppAccessSaver {
                file: self.0,
                state,
                on_saved: None,
            },
        }
    }

    fn unread(file: PrivateFile, failure: AppAccessFailure) -> LoadedAppAccess {
        LoadedAppAccess {
            policy: AppAccessPolicy::new().with_lock_all(true),
            failures: vec![failure],
            saver: AppAccessSaver {
                file,
                state: SavedState::Unread,
                on_saved: None,
            },
        }
    }
}

enum SavedState {
    Unread,
    Writable {
        extra_fields: toml::Table,
        preserved_rules: Vec<toml::Value>,
    },
}

pub(crate) struct AppAccessSaver {
    file: PrivateFile,
    state: SavedState,
    on_saved: Option<Box<dyn Fn(u64, AppAccessPolicy) + Send>>,
}

impl AppAccessSaver {
    pub(crate) const fn is_writable(&self) -> bool {
        matches!(self.state, SavedState::Writable { .. })
    }

    pub(crate) fn with_on_saved(
        mut self,
        callback: impl Fn(u64, AppAccessPolicy) + Send + 'static,
    ) -> Self {
        self.on_saved = Some(Box::new(callback));
        self
    }
}

impl Saver for AppAccessSaver {
    type Value = VersionedAppAccess;
    type Failure = VersionedAppAccessFailure;

    fn save(&mut self, value: &VersionedAppAccess) -> Result<(), VersionedAppAccessFailure> {
        let revision = value.revision;
        let policy = &value.policy;
        let fail = |failure| VersionedAppAccessFailure {
            revision: Some(revision),
            failure,
        };
        let SavedState::Writable {
            extra_fields,
            preserved_rules,
        } = &self.state
        else {
            return Err(fail(AppAccessFailure::SaveRefused));
        };
        if policy.is_default() && preserved_rules.is_empty() && extra_fields.is_empty() {
            self.file
                .remove()
                .map_err(|error| fail(AppAccessFailure::Write(error)))?;
        } else {
            let mut table = extra_fields.clone();
            if policy.lock_all() {
                drop(table.insert(LOCK_ALL_KEY.to_owned(), toml::Value::Boolean(true)));
            }
            let mut encoded_rules = Vec::with_capacity(policy.len() + preserved_rules.len());
            for stored in StoredRule::from_policy(policy) {
                encoded_rules.push(
                    toml::Value::try_from(stored)
                        .map_err(|error| fail(AppAccessFailure::Encode(error)))?,
                );
            }
            encoded_rules.extend(preserved_rules.iter().cloned());
            if !encoded_rules.is_empty() {
                drop(table.insert(RULE_KEY.to_owned(), toml::Value::Array(encoded_rules)));
            }
            let text =
                toml::to_string(&table).map_err(|error| fail(AppAccessFailure::Encode(error)))?;
            self.file
                .replace(&text)
                .map_err(|error| fail(AppAccessFailure::Write(error)))?;
        }
        if let Some(on_saved) = &self.on_saved {
            on_saved(revision, policy.clone());
        }
        Ok(())
    }

    fn stopped() -> VersionedAppAccessFailure {
        VersionedAppAccessFailure {
            revision: None,
            failure: AppAccessFailure::SavingStopped,
        }
    }
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
enum StoredAccess {
    Locked,
    Hidden,
}

impl From<StoredAccess> for AppAccess {
    fn from(access: StoredAccess) -> Self {
        match access {
            StoredAccess::Locked => Self::Locked,
            StoredAccess::Hidden => Self::Hidden,
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
enum StoredRule {
    Package {
        package: StoredName,
        access: StoredAccess,
    },
    Provider {
        provider: StoredName,
        access: StoredAccess,
    },
}

impl StoredRule {
    fn from_policy(policy: &AppAccessPolicy) -> impl Iterator<Item = Self> + '_ {
        policy.iter().filter_map(|(key, access)| {
            let access = match access {
                AppAccess::Shown => return None,
                AppAccess::Locked => StoredAccess::Locked,
                AppAccess::Hidden => StoredAccess::Hidden,
            };
            Some(match key {
                AppAccessKey::Package(package) => Self::Package {
                    package: StoredName(package.clone()),
                    access,
                },
                AppAccessKey::Provider(provider) => Self::Provider {
                    provider: StoredName(provider.as_str().to_owned()),
                    access,
                },
            })
        })
    }
}

#[derive(Deserialize, Serialize)]
#[serde(try_from = "String")]
struct StoredName(String);

impl TryFrom<String> for StoredName {
    type Error = EmptyName;

    fn try_from(name: String) -> Result<Self, Self::Error> {
        if name.trim().is_empty() {
            Err(EmptyName)
        } else {
            Ok(Self(name))
        }
    }
}

#[derive(Debug)]
struct EmptyName;

impl Display for EmptyName {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("the app identifier is empty")
    }
}

impl From<StoredRule> for (AppAccessKey, AppAccess) {
    fn from(stored: StoredRule) -> Self {
        match stored {
            StoredRule::Package { package, access } => {
                (AppAccessKey::Package(package.0), AppAccess::from(access))
            }
            StoredRule::Provider { provider, access } => (
                AppAccessKey::Provider(ProviderId::new(provider.0)),
                AppAccess::from(access),
            ),
        }
    }
}

#[derive(Debug)]
pub enum AppAccessFailure {
    Read(io::Error),
    Malformed(toml::de::Error),
    InvalidLockAllField,
    InvalidRulesField,
    InvalidRule(toml::de::Error),
    Encode(toml::ser::Error),
    Write(io::Error),
    SaveRefused,
    SavingStopped,
}

impl AppAccessFailure {
    #[must_use]
    pub const fn is_load_failure(&self) -> bool {
        matches!(
            self,
            Self::Read(_)
                | Self::Malformed(_)
                | Self::InvalidLockAllField
                | Self::InvalidRulesField
        )
    }
}

impl Display for AppAccessFailure {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Read(_) => "Failed to read saved app access rules",
            Self::Malformed(_) => "Saved app access file is invalid",
            Self::InvalidLockAllField => "Saved app access lock-all field must be a boolean",
            Self::InvalidRulesField => "Saved app access rules field must be an array",
            Self::InvalidRule(_) => "Skipped an unrecognized entry in saved app access rules",
            Self::Encode(_) => "Failed to encode app access rules",
            Self::Write(_) => "Failed to save app access rules",
            Self::SaveRefused => {
                "Cannot save app access rules without replacing the file that could not be read"
            }
            Self::SavingStopped => "Saving app access rules stopped",
        })
    }
}

impl StdError for AppAccessFailure {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Read(error) | Self::Write(error) => Some(error),
            Self::Malformed(error) | Self::InvalidRule(error) => Some(error),
            Self::Encode(error) => Some(error),
            Self::InvalidLockAllField
            | Self::InvalidRulesField
            | Self::SaveRefused
            | Self::SavingStopped => None,
        }
    }
}
