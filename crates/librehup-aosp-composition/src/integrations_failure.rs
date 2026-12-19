// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};

use librehup_aosp_host::ApplicationError;

use crate::service::AccessNoticeError;

#[derive(Debug)]
pub enum IntegrationsFailure {
    ReadMediaAccess(ApplicationError<jni::errors::Error>),
    NotifyDevice(AccessNoticeError),
}

impl Display for IntegrationsFailure {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::ReadMediaAccess(_) => {
                "cannot read whether librehup may follow the media sessions of the device for the \
                 vehicle screen"
            }
            Self::NotifyDevice(_) => {
                "cannot notify the device about the access to the media sessions"
            }
        })
    }
}

impl StdError for IntegrationsFailure {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::ReadMediaAccess(error) => Some(error),
            Self::NotifyDevice(error) => Some(error),
        }
    }
}
