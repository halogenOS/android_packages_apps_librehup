// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};

use librehup_aosp_host::ApplicationError;

#[derive(Debug)]
pub enum NotificationsFailure {
    Configure(ApplicationError<jni::errors::Error>),
    SyncActive(ApplicationError<jni::errors::Error>),
    ReadAccess(ApplicationError<jni::errors::Error>),
    OpenAccessSettings(ApplicationError<jni::errors::Error>),
    Dismiss(ApplicationError<jni::errors::Error>),
    DismissAll(ApplicationError<jni::errors::Error>),
}

impl Display for NotificationsFailure {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Configure(_) => "cannot update the car notification listener configuration",
            Self::SyncActive(_) => "cannot sync active device notifications for the vehicle",
            Self::ReadAccess(_) => "cannot check whether car notification access is granted",
            Self::OpenAccessSettings(_) => "cannot open notification listener access settings",
            Self::Dismiss(_) => "cannot dismiss a car notification on the device",
            Self::DismissAll(_) => "cannot dismiss all car notifications on the device",
        })
    }
}

impl StdError for NotificationsFailure {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Configure(error)
            | Self::SyncActive(error)
            | Self::ReadAccess(error)
            | Self::OpenAccessSettings(error)
            | Self::Dismiss(error)
            | Self::DismissAll(error) => Some(error),
        }
    }
}
