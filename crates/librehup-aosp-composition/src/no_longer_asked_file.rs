// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeSet;
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::io;

use librehup_aosp_permissions::{NoLongerAskedStore, Permission};

use crate::private_file::PrivateFile;
use crate::storage::StorageError;

#[derive(Clone)]
pub(crate) struct NoLongerAskedFile(PrivateFile);

impl NoLongerAskedFile {
    pub(crate) fn locate() -> Result<Self, StorageError> {
        PrivateFile::named("permissions-no-longer-asked").map(Self)
    }

    pub(crate) fn locate_for_nearby_devices() -> Result<Self, StorageError> {
        PrivateFile::named("nearby-devices-no-longer-asked").map(Self)
    }
}

impl NoLongerAskedStore for NoLongerAskedFile {
    type Error = NoLongerAskedError;

    fn read(&mut self) -> Result<BTreeSet<Permission>, Self::Error> {
        let saved = self.0.read().map_err(NoLongerAskedError::Read)?;
        Ok(saved
            .iter()
            .flat_map(|text| text.lines())
            .filter_map(Permission::from_manifest_name)
            .collect())
    }

    fn save(&mut self, permissions: &BTreeSet<Permission>) -> Result<(), Self::Error> {
        let names = permissions
            .iter()
            .map(|permission| permission.manifest_name());
        self.0
            .replace(&names.collect::<Vec<_>>().join("\n"))
            .map_err(NoLongerAskedError::Write)
    }
}

#[derive(Debug)]
pub enum NoLongerAskedError {
    Read(io::Error),
    Write(io::Error),
}

impl Display for NoLongerAskedError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Read(_) => {
                "cannot read the file that contains the permissions the system no longer asks for"
            }
            Self::Write(_) => {
                "cannot write the file that contains the permissions the system no longer asks for"
            }
        })
    }
}

impl StdError for NoLongerAskedError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Read(error) | Self::Write(error) => Some(error),
        }
    }
}
