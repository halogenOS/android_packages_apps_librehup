// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

use librehup_projection_api::{
    ConnectionPhase, ConnectionState, EventError, OpenError, ProjectionSession, Session,
    SessionEvent, SessionId, Transport,
};

#[derive(Debug)]
pub struct Connection<E> {
    state: ConnectionState<E>,
    last_session: u64,
}

impl<E> Connection<E> {
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: ConnectionState::Idle,
            last_session: 0,
        }
    }

    /// # Errors
    /// Rejects an active session or an identifier already used.
    pub fn open_assigned(&mut self, transport: Transport, id: SessionId) -> Result<(), OpenError> {
        if self.state.phase() != ConnectionPhase::Failed
            && let Some(session) = self.state.session()
        {
            return Err(OpenError::SessionActive(session.id()));
        }
        if id.as_u64() <= self.last_session {
            return Err(OpenError::SessionIdExhausted);
        }
        self.last_session = id.as_u64();
        self.state = ConnectionState::AwaitingConsent {
            session: Session::new(id, transport),
        };
        Ok(())
    }

    fn prepare_session(
        &self,
        received: SessionId,
        event: SessionEvent,
    ) -> Result<Session, EventError> {
        let Some(session) = self.state.session() else {
            return Err(EventError::UnexpectedSession {
                current: None,
                received,
            });
        };
        if session.id() != received {
            return Err(EventError::UnexpectedSession {
                current: Some(session.id()),
                received,
            });
        }

        let phase = self.state.phase();
        if !can_follow(event, phase) {
            return Err(EventError::InvalidTransition {
                session: received,
                phase,
                event,
            });
        }
        Ok(session.clone())
    }
}

fn can_follow(event: SessionEvent, phase: ConnectionPhase) -> bool {
    match event {
        SessionEvent::ConsentGranted => phase == ConnectionPhase::AwaitingConsent,
        SessionEvent::Projecting => phase == ConnectionPhase::Connecting,
        SessionEvent::Stopped | SessionEvent::Failed => matches!(
            phase,
            ConnectionPhase::AwaitingConsent
                | ConnectionPhase::Connecting
                | ConnectionPhase::Projecting
        ),
    }
}

impl<E> ProjectionSession for Connection<E> {
    type Failure = E;

    fn open(&mut self, transport: Transport) -> Result<SessionId, OpenError> {
        if self.state.phase() != ConnectionPhase::Failed
            && let Some(session) = self.state.session()
        {
            return Err(OpenError::SessionActive(session.id()));
        }

        let raw_id = self
            .last_session
            .checked_add(1)
            .ok_or(OpenError::SessionIdExhausted)?;
        let id = SessionId::new(raw_id);
        self.open_assigned(transport, id)?;
        Ok(id)
    }

    fn consent_granted(&mut self, session: SessionId) -> Result<(), EventError> {
        let session = self.prepare_session(session, SessionEvent::ConsentGranted)?;
        self.state = ConnectionState::Connecting { session };
        Ok(())
    }

    fn projecting(&mut self, session: SessionId) -> Result<(), EventError> {
        let session = self.prepare_session(session, SessionEvent::Projecting)?;
        self.state = ConnectionState::Projecting { session };
        Ok(())
    }

    fn fail(&mut self, session: SessionId, failure: E) -> Result<(), EventError> {
        let session = self.prepare_session(session, SessionEvent::Failed)?;
        self.state = ConnectionState::Failed { session, failure };
        Ok(())
    }

    fn stop(&mut self, session: SessionId) -> Result<(), EventError> {
        drop(self.prepare_session(session, SessionEvent::Stopped)?);
        self.state = ConnectionState::Idle;
        Ok(())
    }

    fn state(&self) -> &ConnectionState<E> {
        &self.state
    }
}

impl<E> Default for Connection<E> {
    fn default() -> Self {
        Self::new()
    }
}
