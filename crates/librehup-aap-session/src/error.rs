// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Debug, Display, Formatter};
use std::sync::Arc;

use librehup_aap_protocol::{RouterError, SetupError};
use librehup_aap_registry::{CommandKind, Error as RegistryError};
use librehup_projection_api::EventError;

use crate::VideoFailure;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConfigError {
    NoEncodableVideo,
    NoVideoService,
    CommandKindTaken(CommandKind),
}

impl Display for ConfigError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoEncodableVideo => {
                formatter.write_str("the device encodes no video that a vehicle can offer")
            }
            Self::NoVideoService => {
                formatter.write_str("no registered service opens the video sink")
            }
            Self::CommandKindTaken(kind) => {
                write!(
                    formatter,
                    "two services in the session accept the commands of the {kind}"
                )
            }
        }
    }
}

impl StdError for ConfigError {}

#[derive(Debug)]
pub enum Error<E> {
    Setup(SetupError),
    Router(RouterError<E>),
    Service(E),
    UnexpectedService(CommandKind),
    Video(VideoFailure),
    AuthenticationIncomplete,
    Projection(EventError),
    FailureReport {
        failure: Failure<E>,
        refusal: EventError,
    },
}

impl<E> Error<E> {
    #[must_use]
    pub fn rejects_identity(&self) -> bool {
        match self {
            Self::Setup(error) => error.rejects_identity(),
            Self::FailureReport { failure, .. } => failure.error().rejects_identity(),
            Self::Router(_)
            | Self::Service(_)
            | Self::UnexpectedService(_)
            | Self::Video(_)
            | Self::AuthenticationIncomplete
            | Self::Projection(_) => false,
        }
    }
}

impl<E> Display for Error<E> {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Setup(_) => formatter.write_str("cannot set up the AAP session"),
            Self::Router(_) => formatter.write_str("cannot route the messages of the AAP session"),
            Self::Service(_) => formatter.write_str("a vehicle service failed"),
            Self::UnexpectedService(kind) => {
                write!(formatter, "the session opened an unexpected {kind}")
            }
            Self::Video(_) => formatter.write_str("cannot open the video sink"),
            Self::AuthenticationIncomplete => {
                formatter.write_str("authentication completed without a ready setup")
            }
            Self::Projection(_) => {
                formatter.write_str("cannot report a session event to the projection")
            }
            Self::FailureReport { refusal, .. } => write!(
                formatter,
                "cannot report the session failure to the projection ({refusal})"
            ),
        }
    }
}

impl<E: StdError + 'static> StdError for Error<E> {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Setup(error) => Some(error),
            Self::Router(error) => Some(error),
            Self::Service(error) => Some(error),
            Self::Video(error) => Some(error),
            Self::Projection(error) => Some(error),
            Self::FailureReport { failure, .. } => Some(failure),
            Self::UnexpectedService(_) | Self::AuthenticationIncomplete => None,
        }
    }
}

impl<E> From<SetupError> for Error<E> {
    fn from(error: SetupError) -> Self {
        Self::Setup(error)
    }
}

impl<E> From<RouterError<E>> for Error<E> {
    fn from(error: RouterError<E>) -> Self {
        Self::Router(error)
    }
}

impl<E> From<RegistryError<E>> for Error<E> {
    fn from(error: RegistryError<E>) -> Self {
        match error {
            RegistryError::Router(error) => Self::Router(error),
            RegistryError::Service(error) => Self::Service(error),
            RegistryError::UnexpectedService(kind) => Self::UnexpectedService(kind),
        }
    }
}

#[derive(Debug)]
pub struct Failure<E>(Arc<Error<E>>);

impl<E> Clone for Failure<E> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<E> Failure<E> {
    pub(crate) fn new(error: Error<E>) -> Self {
        Self(Arc::new(error))
    }

    #[must_use]
    pub fn error(&self) -> &Error<E> {
        &self.0
    }
}

impl<E> Display for Failure<E> {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        Display::fmt(self.error(), formatter)
    }
}

impl<E: StdError + 'static> StdError for Failure<E> {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        self.error().source()
    }
}

#[derive(Debug)]
pub enum CommandError<E> {
    SessionEnded,
    NotAccepted(CommandKind),
    ServiceUnavailable(CommandKind),
    ServiceNotReady(CommandKind),
    Failed(Failure<E>),
}

impl<E> Display for CommandError<E> {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SessionEnded => formatter.write_str("the projection session has ended"),
            Self::NotAccepted(kind) => {
                write!(formatter, "the session has no {kind}")
            }
            Self::ServiceUnavailable(kind) => {
                write!(formatter, "the vehicle did not offer the {kind}")
            }
            Self::ServiceNotReady(kind) => {
                write!(formatter, "the {kind} is not open yet")
            }
            Self::Failed(_) => formatter.write_str("the command made the AAP session fail"),
        }
    }
}

impl<E: StdError + 'static> StdError for CommandError<E> {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Failed(error) => Some(error),
            Self::SessionEnded
            | Self::NotAccepted(_)
            | Self::ServiceUnavailable(_)
            | Self::ServiceNotReady(_) => None,
        }
    }
}
