// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::io;

use librehup_aosp_playback_capture::{MediaVolume, MediaVolumeStore, SavedVolume};

use crate::private_file::PrivateFile;
use crate::storage::StorageError;

#[derive(Clone)]
pub(crate) struct MediaVolumeFile(PrivateFile);

impl MediaVolumeFile {
    pub(crate) fn locate() -> Result<Self, StorageError> {
        PrivateFile::named("saved-media-volume").map(Self)
    }
}

impl MediaVolumeStore for MediaVolumeFile {
    type Error = MediaVolumeError;

    fn read(&mut self) -> Result<Option<SavedVolume>, Self::Error> {
        let saved = self.0.read().map_err(MediaVolumeError::Read)?;
        Ok(saved.map(|text| {
            text.parse().map_or(SavedVolume::Malformed, |index| {
                SavedVolume::Level(MediaVolume::new(index))
            })
        }))
    }

    fn save(&mut self, volume: MediaVolume) -> Result<(), Self::Error> {
        self.0
            .replace(&volume.index().to_string())
            .map_err(MediaVolumeError::Write)
    }

    fn clear(&mut self) -> Result<(), Self::Error> {
        self.0.remove().map_err(MediaVolumeError::Remove)
    }
}

#[derive(Debug)]
pub enum MediaVolumeError {
    Read(io::Error),
    Write(io::Error),
    Remove(io::Error),
}

impl Display for MediaVolumeError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Read(_) => "cannot read the file that contains the saved media volume",
            Self::Write(_) => "cannot write the file that contains the saved media volume",
            Self::Remove(_) => "cannot remove the file that contains the saved media volume",
        })
    }
}

impl StdError for MediaVolumeError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Read(error) | Self::Write(error) | Self::Remove(error) => Some(error),
        }
    }
}
