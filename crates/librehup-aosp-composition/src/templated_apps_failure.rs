// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};

use librehup_aosp_host::ApplicationError;
use librehup_aosp_templated_app_host::{TemplatedAppHostError, TemplatedAppsError};

#[derive(Debug)]
pub enum TemplatedAppsFailure {
    Open(ApplicationError<jni::errors::Error>),
    Hosting(TemplatedAppHostError<TemplatedAppsError>),
}

impl Display for TemplatedAppsFailure {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Open(_) => "cannot start hosting the templated apps of the device",
            Self::Hosting(_) => "a templated app of the device failed",
        })
    }
}

impl StdError for TemplatedAppsFailure {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Open(error) => Some(error),
            Self::Hosting(error) => Some(error),
        }
    }
}
