// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};

use librehup_aap_protocol::RouterError;

use crate::CommandKind;

#[derive(Debug)]
pub enum Error<E> {
    Router(RouterError<E>),
    Service(E),
    UnexpectedService(CommandKind),
}

impl<E> Display for Error<E> {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Router(_) => formatter.write_str("cannot open or reach a vehicle service"),
            Self::Service(_) => formatter.write_str("a vehicle service failed"),
            Self::UnexpectedService(kind) => {
                write!(formatter, "the session opened an unexpected {kind}")
            }
        }
    }
}

impl<E: StdError + 'static> StdError for Error<E> {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Router(error) => Some(error),
            Self::Service(error) => Some(error),
            Self::UnexpectedService(_) => None,
        }
    }
}

impl<E> From<RouterError<E>> for Error<E> {
    fn from(error: RouterError<E>) -> Self {
        Self::Router(error)
    }
}
