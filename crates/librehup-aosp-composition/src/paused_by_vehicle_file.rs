// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeSet;
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::io;

use librehup_media_core::PackageName;
use librehup_media_sessions::{Feed, PausedByVehicleStore, SessionKey, SessionTag};
use serde::{Deserialize, Serialize};

use crate::private_file::PrivateFile;
#[cfg(target_os = "android")]
use crate::storage::StorageError;

#[cfg(test)]
mod tests;

pub(crate) struct PausedByVehicleFile(PrivateFile);

impl PausedByVehicleFile {
    #[cfg(target_os = "android")]
    pub(crate) fn locate() -> Result<Self, StorageError> {
        PrivateFile::named("paused-by-vehicle").map(Self)
    }
}

#[derive(Default, Deserialize, Serialize)]
struct StoredPausedSessions {
    #[serde(default)]
    session: Vec<StoredSession>,
}

#[derive(Deserialize, Serialize)]
struct StoredSession {
    package: String,
    #[serde(flatten)]
    feed: StoredFeed,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "feed", rename_all = "kebab-case")]
enum StoredFeed {
    SdkTrack,
    MediaSession { tag: String },
}

impl From<&SessionKey> for StoredSession {
    fn from(key: &SessionKey) -> Self {
        Self {
            package: key.package.as_str().to_owned(),
            feed: match &key.feed {
                Feed::SdkTrack => StoredFeed::SdkTrack,
                Feed::MediaSession(tag) => StoredFeed::MediaSession {
                    tag: tag.as_str().to_owned(),
                },
            },
        }
    }
}

impl From<StoredSession> for SessionKey {
    fn from(stored: StoredSession) -> Self {
        Self {
            package: PackageName::new(stored.package),
            feed: match stored.feed {
                StoredFeed::SdkTrack => Feed::SdkTrack,
                StoredFeed::MediaSession { tag } => Feed::MediaSession(SessionTag::new(tag)),
            },
        }
    }
}

impl PausedByVehicleStore for PausedByVehicleFile {
    type Error = PausedByVehicleError;

    fn read(&mut self) -> Result<BTreeSet<SessionKey>, Self::Error> {
        let Some(text) = self.0.read().map_err(PausedByVehicleError::Read)? else {
            return Ok(BTreeSet::new());
        };
        let stored: StoredPausedSessions =
            toml::from_str(&text).map_err(PausedByVehicleError::Malformed)?;
        Ok(stored.session.into_iter().map(SessionKey::from).collect())
    }

    fn save(&mut self, paused: &BTreeSet<SessionKey>) -> Result<(), Self::Error> {
        let stored = StoredPausedSessions {
            session: paused.iter().map(StoredSession::from).collect(),
        };
        let text = toml::to_string(&stored).map_err(PausedByVehicleError::Encode)?;
        self.0.replace(&text).map_err(PausedByVehicleError::Write)
    }
}

#[derive(Debug)]
pub enum PausedByVehicleError {
    Read(io::Error),
    Malformed(toml::de::Error),
    Encode(toml::ser::Error),
    Write(io::Error),
}

impl Display for PausedByVehicleError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Read(_) => "cannot read the file that lists the sessions the vehicle paused",
            Self::Malformed(_) => {
                "the file that lists the sessions the vehicle paused is malformed"
            }
            Self::Encode(_) => "cannot encode the sessions the vehicle paused",
            Self::Write(_) => "cannot write the file that lists the sessions the vehicle paused",
        })
    }
}

impl StdError for PausedByVehicleError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Read(error) | Self::Write(error) => Some(error),
            Self::Malformed(error) => Some(error),
            Self::Encode(error) => Some(error),
        }
    }
}
