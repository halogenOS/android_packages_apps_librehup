// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_aap_driver::Outcome;

use crate::vehicle_services::DriveError;

pub(crate) fn rejects_certificate(outcome: &Result<Outcome, DriveError>) -> bool {
    outcome
        .as_ref()
        .err()
        .is_some_and(drive_rejects_certificate)
}

fn drive_rejects_certificate(error: &DriveError) -> bool {
    match error {
        DriveError::Session(failure) => failure.error().rejects_identity(),
        DriveError::Combined { first, second } => {
            drive_rejects_certificate(first) || drive_rejects_certificate(second)
        }
        DriveError::Io { .. }
        | DriveError::ReaderStopped
        | DriveError::WriterStopped
        | DriveError::DriverStopped => false,
    }
}
