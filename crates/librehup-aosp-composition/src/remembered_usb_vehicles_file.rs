// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeSet;
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::io;

use librehup_usb_transport::UsbVehicleIdentity;
use serde::{Deserialize, Serialize};

use crate::private_file::PrivateFile;
#[cfg(target_os = "android")]
use crate::storage::StorageError;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
struct RememberedUsbVehicles {
    vehicles: BTreeSet<UsbVehicleIdentity>,
}

impl RememberedUsbVehicles {
    const fn new() -> Self {
        Self {
            vehicles: BTreeSet::new(),
        }
    }

    fn contains(&self, identity: &UsbVehicleIdentity) -> bool {
        self.vehicles.contains(identity)
    }

    fn remember(&mut self, identity: UsbVehicleIdentity) {
        self.vehicles.extend([identity]);
    }

    fn encode(&self) -> Result<String, UsbVehiclesEncodeError> {
        let stored = StoredUsbVehicles {
            vehicles: self
                .vehicles
                .iter()
                .map(|vehicle| StoredUsbVehicle {
                    manufacturer: vehicle.manufacturer.clone(),
                    model: vehicle.model.clone(),
                    description: vehicle.description.clone(),
                    version: vehicle.version.clone(),
                    serial: vehicle.serial.clone(),
                })
                .collect(),
        };
        toml::to_string(&stored).map_err(UsbVehiclesEncodeError)
    }

    fn decode(text: &str) -> Result<Self, UsbVehiclesDecodeError> {
        let stored: StoredUsbVehicles = toml::from_str(text).map_err(UsbVehiclesDecodeError)?;
        let vehicles = stored
            .vehicles
            .into_iter()
            .map(|vehicle| {
                UsbVehicleIdentity::new(
                    vehicle.manufacturer,
                    vehicle.model,
                    vehicle.description,
                    vehicle.version,
                    vehicle.serial,
                )
            })
            .collect();
        Ok(Self { vehicles })
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct StoredUsbVehicles {
    #[serde(default)]
    vehicles: Vec<StoredUsbVehicle>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct StoredUsbVehicle {
    manufacturer: String,
    model: String,
    description: Option<String>,
    version: Option<String>,
    serial: Option<String>,
}

#[derive(Debug)]
pub struct UsbVehiclesEncodeError(toml::ser::Error);

impl Display for UsbVehiclesEncodeError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("the remembered USB vehicles cannot be written as text")
    }
}

impl StdError for UsbVehiclesEncodeError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        Some(&self.0)
    }
}

#[derive(Debug)]
pub struct UsbVehiclesDecodeError(toml::de::Error);

impl Display for UsbVehiclesDecodeError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("the remembered USB vehicles are unreadable")
    }
}

impl StdError for UsbVehiclesDecodeError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        Some(&self.0)
    }
}

pub(crate) struct RememberedUsbVehiclesFile(PrivateFile);

struct LoadedRememberedUsbVehicles {
    vehicles: RememberedUsbVehicles,
    writable: bool,
    failure: Option<RememberedUsbVehiclesFailure>,
}

impl RememberedUsbVehiclesFile {
    #[cfg(target_os = "android")]
    pub(crate) fn locate() -> Result<Self, StorageError> {
        PrivateFile::named("remembered-usb-vehicles.toml").map(Self)
    }

    fn load(&self) -> LoadedRememberedUsbVehicles {
        match self.0.read() {
            Ok(None) => LoadedRememberedUsbVehicles {
                vehicles: RememberedUsbVehicles::new(),
                writable: true,
                failure: None,
            },
            Ok(Some(text)) => match RememberedUsbVehicles::decode(&text) {
                Ok(vehicles) => LoadedRememberedUsbVehicles {
                    vehicles,
                    writable: true,
                    failure: None,
                },
                Err(error) => LoadedRememberedUsbVehicles {
                    vehicles: RememberedUsbVehicles::new(),
                    writable: false,
                    failure: Some(RememberedUsbVehiclesFailure::Malformed(error)),
                },
            },
            Err(error) => LoadedRememberedUsbVehicles {
                vehicles: RememberedUsbVehicles::new(),
                writable: false,
                failure: Some(RememberedUsbVehiclesFailure::Read(error)),
            },
        }
    }

    fn save(&self, vehicles: &RememberedUsbVehicles) -> Result<(), RememberedUsbVehiclesFailure> {
        let text = vehicles
            .encode()
            .map_err(RememberedUsbVehiclesFailure::Encode)?;
        self.0
            .replace(&text)
            .map_err(RememberedUsbVehiclesFailure::Write)
    }
}

pub(crate) struct RememberedUsbVehiclesStore {
    file: RememberedUsbVehiclesFile,
    vehicles: RememberedUsbVehicles,
    writable: bool,
}

impl RememberedUsbVehiclesStore {
    pub(crate) fn load(
        file: RememberedUsbVehiclesFile,
    ) -> (Self, Option<RememberedUsbVehiclesFailure>) {
        let LoadedRememberedUsbVehicles {
            vehicles,
            writable,
            failure,
        } = file.load();
        (
            Self {
                file,
                vehicles,
                writable,
            },
            failure,
        )
    }

    #[must_use]
    pub(crate) fn contains(&self, identity: &UsbVehicleIdentity) -> bool {
        self.vehicles.contains(identity)
    }

    pub(crate) fn remember(
        &mut self,
        identity: UsbVehicleIdentity,
    ) -> Result<(), RememberedUsbVehiclesFailure> {
        if !self.writable {
            return Err(RememberedUsbVehiclesFailure::SaveRefused);
        }
        if self.vehicles.contains(&identity) {
            return Ok(());
        }
        let mut updated = self.vehicles.clone();
        updated.remember(identity);
        self.file.save(&updated)?;
        self.vehicles = updated;
        Ok(())
    }
}

#[derive(Debug)]
pub enum RememberedUsbVehiclesFailure {
    Read(io::Error),
    Malformed(UsbVehiclesDecodeError),
    Encode(UsbVehiclesEncodeError),
    Write(io::Error),
    SaveRefused,
}

impl Display for RememberedUsbVehiclesFailure {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Read(_) => "cannot read the remembered USB vehicles file",
            Self::Malformed(_) => "the remembered USB vehicles file is malformed",
            Self::Encode(_) => "cannot encode the remembered USB vehicles",
            Self::Write(_) => "cannot save the remembered USB vehicles file",
            Self::SaveRefused => {
                "cannot save remembered USB vehicles without overwriting the unreadable file"
            }
        })
    }
}

impl StdError for RememberedUsbVehiclesFailure {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Read(error) | Self::Write(error) => Some(error),
            Self::Malformed(error) => Some(error),
            Self::Encode(error) => Some(error),
            Self::SaveRefused => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use librehup_usb_transport::UsbVehicleIdentity;

    use super::{
        RememberedUsbVehicles, RememberedUsbVehiclesFailure, RememberedUsbVehiclesFile,
        RememberedUsbVehiclesStore,
    };
    use crate::private_file::PrivateFile;
    use crate::private_file::tests::{scratch_directory, scratch_file};

    fn sample_vehicle(serial: &str) -> UsbVehicleIdentity {
        UsbVehicleIdentity::new(
            "MotorWorks",
            "Touring",
            Some("Commuter Head Unit".to_owned()),
            Some("1.0".to_owned()),
            Some(serial.to_owned()),
        )
    }

    #[test]
    fn remembered_usb_vehicles_round_trip_and_deduplicate() {
        let first = UsbVehicleIdentity::new(
            "MotorWorks",
            "Touring",
            Some("Daily Commuter".to_owned()),
            Some("1.0".to_owned()),
            Some("SERIAL-1".to_owned()),
        );
        let second = UsbVehicleIdentity::new("MotorWorks", "Roadster Unit", None, None, None);

        let mut remembered = RememberedUsbVehicles::new();
        assert!(remembered.vehicles.is_empty());
        remembered.remember(first.clone());
        remembered.remember(first.clone());
        remembered.remember(second.clone());
        assert_eq!(remembered.vehicles.len(), 2);
        assert!(remembered.contains(&first));
        assert!(remembered.contains(&second));

        let encoded = match remembered.encode() {
            Ok(text) => text,
            Err(error) => panic!("encoding remembered USB vehicles failed: {error}"),
        };
        let decoded = match RememberedUsbVehicles::decode(&encoded) {
            Ok(vehicles) => vehicles,
            Err(error) => panic!("decoding remembered USB vehicles failed: {error}"),
        };
        assert_eq!(decoded, remembered);
        assert_eq!(decoded.vehicles.len(), 2);
    }

    #[test]
    fn decode_empty_document_returns_empty_set_and_rejects_malformed_input() {
        assert_eq!(
            RememberedUsbVehicles::decode("").ok(),
            Some(RememberedUsbVehicles::new())
        );
        assert_eq!(
            RememberedUsbVehicles::decode("vehicles = []\n").ok(),
            Some(RememberedUsbVehicles::new())
        );

        assert!(RememberedUsbVehicles::decode("not valid toml = [").is_err());
        assert!(RememberedUsbVehicles::decode("unknown_key = true\n").is_err());
        assert!(
            RememberedUsbVehicles::decode("[[vehicles]]\nmanufacturer = \"MotorWorks\"\n").is_err()
        );
        assert!(
            RememberedUsbVehicles::decode(
                "[[vehicles]]\nmanufacturer = \"MotorWorks\"\nmodel = \"Touring\"\nextra = 1\n"
            )
            .is_err()
        );
        assert!(
            RememberedUsbVehicles::decode(
                "[[vehicles]]\nmanufacturer = \"MotorWorks\"\nmodel = \"Touring\"\nserial = 42\n"
            )
            .is_err()
        );
    }

    #[test]
    fn missing_file_loads_empty_and_writable_and_persists_remembered_vehicles() {
        let path = scratch_directory("usb-vehicles-missing").join("remembered-usb-vehicles.toml");
        let vehicle = sample_vehicle("SN-01");

        let (mut store, failure) = RememberedUsbVehiclesStore::load(RememberedUsbVehiclesFile(
            PrivateFile::at(path.clone()),
        ));
        assert!(failure.is_none());
        assert!(store.writable);
        assert!(!store.contains(&vehicle));
        assert!(store.remember(vehicle.clone()).is_ok());
        assert!(store.remember(vehicle.clone()).is_ok());
        assert!(store.contains(&vehicle));

        let (reloaded, failure) =
            RememberedUsbVehiclesStore::load(RememberedUsbVehiclesFile(PrivateFile::at(path)));
        assert!(failure.is_none());
        assert!(reloaded.writable);
        assert!(reloaded.contains(&vehicle));
    }

    #[test]
    fn malformed_file_fails_closed_and_is_never_overwritten() {
        let file = scratch_file("usb-vehicles-malformed");
        let corrupt = "[[vehicles]]\nmanufacturer = [broken\n";
        file.replace(corrupt)
            .unwrap_or_else(|error| panic!("{error}"));
        let vehicle = sample_vehicle("SN-02");

        let (mut store, failure) =
            RememberedUsbVehiclesStore::load(RememberedUsbVehiclesFile(file.clone()));
        assert!(matches!(
            failure,
            Some(RememberedUsbVehiclesFailure::Malformed(_))
        ));
        assert!(!store.writable);
        assert!(!store.contains(&vehicle));
        assert!(matches!(
            store.remember(vehicle.clone()),
            Err(RememberedUsbVehiclesFailure::SaveRefused)
        ));
        assert!(!store.contains(&vehicle));
        assert_eq!(file.read().ok().flatten().as_deref(), Some(corrupt));
    }

    #[test]
    fn unreadable_directory_path_fails_closed() {
        let directory = scratch_directory("usb-vehicles-unreadable");
        let bad_file = directory.join("remembered-usb-vehicles.toml");
        fs::create_dir(&bad_file).unwrap_or_else(|error| panic!("{error}"));
        let vehicle = sample_vehicle("SN-03");

        let (mut store, failure) =
            RememberedUsbVehiclesStore::load(RememberedUsbVehiclesFile(PrivateFile::at(bad_file)));
        assert!(matches!(
            failure,
            Some(RememberedUsbVehiclesFailure::Read(_))
        ));
        assert!(!store.writable);
        assert!(!store.contains(&vehicle));
        assert!(matches!(
            store.remember(vehicle),
            Err(RememberedUsbVehiclesFailure::SaveRefused)
        ));
    }
}
