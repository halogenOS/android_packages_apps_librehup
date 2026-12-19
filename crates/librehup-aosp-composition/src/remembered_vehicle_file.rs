// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::io;

use librehup_vehicle_memory::{DecodeError, Decoded, EncodeError, RememberedVehicle};

use crate::private_file::PrivateFile;
use crate::storage::StorageError;

pub(crate) struct RememberedVehicleFile(PrivateFile);

impl RememberedVehicleFile {
    pub(crate) fn locate() -> Result<Self, StorageError> {
        PrivateFile::named("remembered_vehicle").map(Self)
    }

    pub(crate) fn read(&self) -> Result<Option<Decoded>, RememberedVehicleError> {
        let Some(text) = self.0.read().map_err(RememberedVehicleError::Read)? else {
            return Ok(None);
        };
        RememberedVehicle::decode(&text)
            .map(Some)
            .map_err(RememberedVehicleError::Malformed)
    }

    pub(crate) fn save(&self, vehicle: &RememberedVehicle) -> Result<(), RememberedVehicleError> {
        let text = vehicle.encode().map_err(RememberedVehicleError::Encode)?;
        self.0.replace(&text).map_err(RememberedVehicleError::Write)
    }
}

#[derive(Debug)]
pub enum RememberedVehicleError {
    Read(io::Error),
    Malformed(DecodeError),
    Encode(EncodeError),
    Write(io::Error),
}

impl Display for RememberedVehicleError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Read(_) => "cannot read the file of the remembered vehicle",
            Self::Malformed(_) => "the file of the remembered vehicle is malformed",
            Self::Encode(_) => "cannot encode the remembered vehicle",
            Self::Write(_) => "cannot write the file of the remembered vehicle",
        })
    }
}

impl StdError for RememberedVehicleError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Read(error) | Self::Write(error) => Some(error),
            Self::Malformed(error) => Some(error),
            Self::Encode(error) => Some(error),
        }
    }
}
