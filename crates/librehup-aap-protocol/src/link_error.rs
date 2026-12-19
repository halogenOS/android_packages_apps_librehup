// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};

use crate::{Error, SecurityError};

#[derive(Debug)]
pub enum LinkError {
    Framing(Error),
    Security(SecurityError),
    LinkFailed,
}

impl Display for LinkError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Framing(_) => formatter.write_str("message framing on the encrypted link failed"),
            Self::Security(_) => formatter.write_str("TLS on the encrypted link failed"),
            Self::LinkFailed => formatter.write_str("encrypted message link has failed"),
        }
    }
}

impl StdError for LinkError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Framing(error) => Some(error),
            Self::Security(error) => Some(error),
            Self::LinkFailed => None,
        }
    }
}

impl From<Error> for LinkError {
    fn from(error: Error) -> Self {
        Self::Framing(error)
    }
}

impl From<SecurityError> for LinkError {
    fn from(error: SecurityError) -> Self {
        Self::Security(error)
    }
}
