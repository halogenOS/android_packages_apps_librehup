// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MediaVolume(i32);

impl MediaVolume {
    #[must_use]
    pub const fn new(index: i32) -> Self {
        Self(index)
    }

    #[must_use]
    pub const fn index(self) -> i32 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SavedVolume {
    Level(MediaVolume),
    Malformed,
}

pub trait MediaVolumeStore {
    type Error;

    /// # Errors
    /// Returns the failure to read the media volume to put back.
    fn read(&mut self) -> Result<Option<SavedVolume>, Self::Error>;

    /// # Errors
    /// Returns the failure to save `volume`.
    fn save(&mut self, volume: MediaVolume) -> Result<(), Self::Error>;

    /// # Errors
    /// Returns the failure to remove the saved media volume.
    fn clear(&mut self) -> Result<(), Self::Error>;
}
