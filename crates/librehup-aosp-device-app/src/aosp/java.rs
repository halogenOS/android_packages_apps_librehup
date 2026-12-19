// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::num::TryFromIntError;

use librehup_aosp_composition::NearbyDevicesError;
use librehup_aosp_host::ApplicationError;
use librehup_aosp_screen::FactsError;

#[derive(Debug)]
pub(crate) enum JavaError {
    Jni(jni::errors::Error),
    Application(ApplicationError<jni::errors::Error>),
    NearbyDevices(NearbyDevicesError),
    Number(TryFromIntError),
    Facts(FactsError),
    ReadDisplay(lavashell_aosp::JavaObjectError),
    ReadConfiguration(lavashell_aosp::JavaObjectError),
}

impl From<jni::errors::Error> for JavaError {
    fn from(error: jni::errors::Error) -> Self {
        Self::Jni(error)
    }
}

impl From<ApplicationError<jni::errors::Error>> for JavaError {
    fn from(error: ApplicationError<jni::errors::Error>) -> Self {
        Self::Application(error)
    }
}

impl From<TryFromIntError> for JavaError {
    fn from(error: TryFromIntError) -> Self {
        Self::Number(error)
    }
}

impl From<FactsError> for JavaError {
    fn from(error: FactsError) -> Self {
        Self::Facts(error)
    }
}

impl Display for JavaError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Jni(_) => "a Java call from the device screen failed",
            Self::Application(_) => "a Java call from the device app failed",
            Self::NearbyDevices(_) => "cannot learn whether the system allows Nearby devices",
            Self::Number(_) => "the system reported a number out of range",
            Self::Facts(_) => "cannot read the facts of the device screen from the system",
            Self::ReadDisplay(_) => "cannot read the display that shows the device screen",
            Self::ReadConfiguration(_) => {
                "cannot read the system configuration for the device screen"
            }
        })
    }
}

impl StdError for JavaError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Jni(error) => Some(error),
            Self::Application(error) => Some(error),
            Self::NearbyDevices(error) => Some(error),
            Self::Number(error) => Some(error),
            Self::Facts(error) => Some(error),
            Self::ReadDisplay(error) | Self::ReadConfiguration(error) => Some(error),
        }
    }
}
