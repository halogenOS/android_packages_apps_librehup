// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::io;

use librehup_aap_session::Failure;
use librehup_cause_chain::CauseChain;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum IoOperation {
    StartReader,
    StartWriter,
    Read,
    Write,
    Flush,
    CancelRead,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum IoWorker {
    Reader,
    Writer,
}

#[derive(Debug)]
pub enum DriveError<E> {
    Session(Failure<E>),
    Io {
        operation: IoOperation,
        error: io::Error,
    },
    ReaderStopped,
    WriterStopped,
    DriverStopped,
    Combined {
        first: Box<DriveError<E>>,
        second: Box<DriveError<E>>,
    },
}

impl<E> DriveError<E> {
    #[must_use]
    pub fn io(operation: IoOperation, error: io::Error) -> Self {
        Self::Io { operation, error }
    }

    #[must_use]
    pub fn combine(first: Self, second: Self) -> Self {
        Self::Combined {
            first: Box::new(first),
            second: Box::new(second),
        }
    }
}

impl<E: StdError + 'static> Display for DriveError<E> {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Session(_) => formatter.write_str("the AAP session failed"),
            Self::Io { operation, .. } => {
                write!(formatter, "AAP stream operation {operation:?} failed")
            }
            Self::ReaderStopped => {
                formatter.write_str("the AAP stream reader stopped unexpectedly")
            }
            Self::WriterStopped => {
                formatter.write_str("the AAP stream writer stopped unexpectedly")
            }
            Self::DriverStopped => formatter.write_str("the AAP session driver panicked"),
            Self::Combined { second, .. } => write!(
                formatter,
                "a step after the failure also failed ({})",
                CauseChain(second.as_ref())
            ),
        }
    }
}

impl<E: StdError + 'static> StdError for DriveError<E> {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Session(error) => Some(error),
            Self::Io { error, .. } => Some(error),
            Self::Combined { first, .. } => Some(first),
            Self::ReaderStopped | Self::WriterStopped | Self::DriverStopped => None,
        }
    }
}
