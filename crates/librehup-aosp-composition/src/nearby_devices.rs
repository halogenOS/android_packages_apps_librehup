// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::{BTreeMap, BTreeSet};
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};

use librehup_aosp_permissions::{AskOnError, Permission};
use librehup_permissions::Grant;

use crate::no_longer_asked_file::{NoLongerAskedError, NoLongerAskedFile};
use crate::storage::StorageError;

type Answers = Result<BTreeMap<Permission, Grant>, AskOnError<NoLongerAskedError>>;

/// # Errors
/// Returns a failed read of the permissions or of the file of the refusals.
pub fn read_nearby_devices() -> Result<Grant, NearbyDevicesError> {
    answer_with(librehup_aosp_permissions::current_answers)
}

/// # Errors
/// Returns a failed prompt, or a failed read of the permissions or of the file of the refusals.
pub fn ask_for_nearby_devices() -> Result<Grant, NearbyDevicesError> {
    answer_with(librehup_aosp_permissions::ask_on_launcher)
}

fn answer_with(
    answer: impl FnOnce(&BTreeSet<Permission>, &mut NoLongerAskedFile) -> Answers,
) -> Result<Grant, NearbyDevicesError> {
    let mut refusals =
        NoLongerAskedFile::locate_for_nearby_devices().map_err(NearbyDevicesError::Locate)?;
    let answers = answer(&BTreeSet::from(Permission::NEARBY_DEVICES), &mut refusals)
        .map_err(NearbyDevicesError::Answer)?;
    Ok(Grant::combined(answers.into_values()))
}

#[derive(Debug)]
pub enum NearbyDevicesError {
    Locate(StorageError),
    Answer(AskOnError<NoLongerAskedError>),
}

impl Display for NearbyDevicesError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Locate(_) => "cannot locate the file of the refused Nearby devices permissions",
            Self::Answer(_) => "cannot learn whether the system allows Nearby devices",
        })
    }
}

impl StdError for NearbyDevicesError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Locate(error) => Some(error),
            Self::Answer(error) => Some(error),
        }
    }
}
