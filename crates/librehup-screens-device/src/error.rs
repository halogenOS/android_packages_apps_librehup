// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error;
use std::fmt::{self, Display, Formatter};

use lavashell_core::animation::KeyframesError;

#[derive(Clone, Debug)]
pub enum DeviceScreenError {
    DecodeIcons(lavashell_lucide::Error),
    LoaderTurn(KeyframesError),
}

impl Display for DeviceScreenError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::DecodeIcons(_) => {
                formatter.write_str("cannot decode the icons of the device screen")
            }
            Self::LoaderTurn(_) => formatter.write_str("cannot build the turn of the loader"),
        }
    }
}

impl Error for DeviceScreenError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::DecodeIcons(error) => Some(error),
            Self::LoaderTurn(error) => Some(error),
        }
    }
}
