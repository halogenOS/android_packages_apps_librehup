// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

mod shell_key;
mod unlock;
mod vehicle;
mod video;

pub use shell_key::ShellKey;
pub use unlock::{UnlockKey, UnlockPromptState};
pub use vehicle::{VehicleDisplay, VehicleScreen};
pub use video::{
    ContentInsets, FramePosition, PixelAspectRatio, PixelInsets, PixelRect, PixelSize, TouchAction,
    VehicleTouch, VehicleVideo, VehicleVideoError,
};

use std::error::Error;
use std::fmt::{Display, Formatter};

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum ProjectionMode {
    #[default]
    Normal,
    Safe,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum TransportKind {
    Usb,
    Wireless,
    Forwarded,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct TransportId(String);

impl TransportId {
    #[must_use]
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct Transport {
    id: TransportId,
    kind: TransportKind,
}

impl Transport {
    #[must_use]
    pub fn new(id: TransportId, kind: TransportKind) -> Self {
        Self { id, kind }
    }

    #[must_use]
    pub fn id(&self) -> &TransportId {
        &self.id
    }

    #[must_use]
    pub fn kind(&self) -> TransportKind {
        self.kind
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct SessionId(u64);

impl SessionId {
    #[must_use]
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    #[must_use]
    pub const fn as_u64(self) -> u64 {
        self.0
    }
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct Session {
    id: SessionId,
    transport: Transport,
}

impl Session {
    #[must_use]
    pub fn new(id: SessionId, transport: Transport) -> Self {
        Self { id, transport }
    }

    #[must_use]
    pub fn id(&self) -> SessionId {
        self.id
    }

    #[must_use]
    pub fn transport(&self) -> &Transport {
        &self.transport
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConnectionPhase {
    Idle,
    AwaitingConsent,
    Connecting,
    Projecting,
    Failed,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ConnectionState<E> {
    Idle,
    AwaitingConsent { session: Session },
    Connecting { session: Session },
    Projecting { session: Session },
    Failed { session: Session, failure: E },
}

impl<E> ConnectionState<E> {
    #[must_use]
    pub fn phase(&self) -> ConnectionPhase {
        match self {
            Self::Idle => ConnectionPhase::Idle,
            Self::AwaitingConsent { .. } => ConnectionPhase::AwaitingConsent,
            Self::Connecting { .. } => ConnectionPhase::Connecting,
            Self::Projecting { .. } => ConnectionPhase::Projecting,
            Self::Failed { .. } => ConnectionPhase::Failed,
        }
    }

    #[must_use]
    pub fn session(&self) -> Option<&Session> {
        match self {
            Self::Idle => None,
            Self::AwaitingConsent { session }
            | Self::Connecting { session }
            | Self::Projecting { session }
            | Self::Failed { session, .. } => Some(session),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SessionEvent {
    ConsentGranted,
    Projecting,
    Stopped,
    Failed,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum OpenError {
    SessionActive(SessionId),
    SessionIdExhausted,
}

impl Display for OpenError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SessionActive(id) => write!(formatter, "session {} is active", id.as_u64()),
            Self::SessionIdExhausted => formatter.write_str("session identifiers are exhausted"),
        }
    }
}

impl Error for OpenError {}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum EventError {
    UnexpectedSession {
        current: Option<SessionId>,
        received: SessionId,
    },
    InvalidTransition {
        session: SessionId,
        phase: ConnectionPhase,
        event: SessionEvent,
    },
}

impl Display for EventError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnexpectedSession { current, received } => write!(
                formatter,
                "session {} does not match the current session {current:?}",
                received.as_u64()
            ),
            Self::InvalidTransition {
                session,
                phase,
                event,
            } => write!(
                formatter,
                "event {event:?} is invalid for session {} in {phase:?}",
                session.as_u64()
            ),
        }
    }
}

impl Error for EventError {}

pub trait ProjectionSession {
    type Failure;

    /// # Errors
    /// Returns an error when a session is active or the identifier space is exhausted.
    fn open(&mut self, transport: Transport) -> Result<SessionId, OpenError>;

    /// # Errors
    /// Returns an error without changing state for a stale session or invalid transition.
    fn consent_granted(&mut self, session: SessionId) -> Result<(), EventError>;

    /// # Errors
    /// Returns an error without changing state for a stale session or invalid transition.
    fn projecting(&mut self, session: SessionId) -> Result<(), EventError>;

    /// # Errors
    /// Returns an error without changing state for a stale session or invalid transition.
    fn fail(&mut self, session: SessionId, failure: Self::Failure) -> Result<(), EventError>;

    /// # Errors
    /// Returns an error without changing state for a stale session or when no session is active.
    fn stop(&mut self, session: SessionId) -> Result<(), EventError>;

    #[must_use]
    fn state(&self) -> &ConnectionState<Self::Failure>;
}
