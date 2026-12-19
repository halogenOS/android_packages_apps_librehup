// SPDX-License-Identifier: GPL-3.0-only

use librehup_projection_api::{
    ConnectionPhase, ConnectionState, EventError, OpenError, ProjectionSession, Session,
    SessionEvent, SessionId, Transport, TransportId, TransportKind,
};
use librehup_projection_core::Connection;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum TestFailure {
    ConnectionLost,
}

fn transport(kind: TransportKind) -> Transport {
    let name = match kind {
        TransportKind::Usb => "usb-accessory-1",
        TransportKind::Wireless => "wireless-receiver-1",
        TransportKind::Forwarded => "forwarded-receiver-1",
    };
    Transport::new(TransportId::new(name), kind)
}

fn open(
    connection: &mut dyn ProjectionSession<Failure = TestFailure>,
    kind: TransportKind,
) -> SessionId {
    match connection.open(transport(kind)) {
        Ok(session) => session,
        Err(error) => panic!("failed to open test session: {error}"),
    }
}

fn assert_open_lifecycle(kind: TransportKind) {
    let mut connection = Connection::<TestFailure>::new();
    assert_eq!(connection.state(), &ConnectionState::Idle);

    let session = open(&mut connection, kind);
    let state = connection.state();
    assert_eq!(state.phase(), ConnectionPhase::AwaitingConsent);
    assert_eq!(state.session().map(Session::id), Some(session));
    assert_eq!(
        state.session().map(|value| value.transport().kind()),
        Some(kind)
    );

    assert!(connection.consent_granted(session).is_ok());
    assert_eq!(connection.state().phase(), ConnectionPhase::Connecting);

    assert!(connection.projecting(session).is_ok());
    assert_eq!(connection.state().phase(), ConnectionPhase::Projecting);

    assert!(connection.stop(session).is_ok());
    assert_eq!(connection.state(), &ConnectionState::Idle);
}

#[test]
fn usb_session_opens_and_stops() {
    assert_open_lifecycle(TransportKind::Usb);
}

#[test]
fn wireless_session_opens_and_stops() {
    assert_open_lifecycle(TransportKind::Wireless);
}

#[test]
fn failure_retains_its_type_and_permits_retry() {
    let mut connection = Connection::new();
    let failed_session = open(&mut connection, TransportKind::Wireless);
    assert!(connection.consent_granted(failed_session).is_ok());
    assert!(
        connection
            .fail(failed_session, TestFailure::ConnectionLost)
            .is_ok()
    );

    assert_eq!(
        connection.state(),
        &ConnectionState::Failed {
            session: Session::new(failed_session, transport(TransportKind::Wireless)),
            failure: TestFailure::ConnectionLost,
        }
    );

    let retry = open(&mut connection, TransportKind::Usb);
    assert_ne!(retry, failed_session);
    assert_eq!(connection.state().phase(), ConnectionPhase::AwaitingConsent);
    assert_eq!(
        connection
            .state()
            .session()
            .map(|session| session.transport().kind()),
        Some(TransportKind::Usb)
    );
}

#[test]
fn invalid_transitions_leave_state_unchanged() {
    let mut connection = Connection::<TestFailure>::new();
    let session = open(&mut connection, TransportKind::Usb);

    assert_eq!(
        connection.projecting(session),
        Err(EventError::InvalidTransition {
            session,
            phase: ConnectionPhase::AwaitingConsent,
            event: SessionEvent::Projecting,
        })
    );
    assert_eq!(connection.state().phase(), ConnectionPhase::AwaitingConsent);
    assert_eq!(
        connection.open(transport(TransportKind::Wireless)),
        Err(OpenError::SessionActive(session))
    );
    assert_eq!(connection.state().phase(), ConnectionPhase::AwaitingConsent);

    assert!(connection.consent_granted(session).is_ok());
    assert_eq!(
        connection.consent_granted(session),
        Err(EventError::InvalidTransition {
            session,
            phase: ConnectionPhase::Connecting,
            event: SessionEvent::ConsentGranted,
        })
    );
    assert_eq!(connection.state().phase(), ConnectionPhase::Connecting);
}

#[test]
fn stale_events_cannot_overwrite_a_newer_session() {
    let mut connection = Connection::new();
    let stale = open(&mut connection, TransportKind::Usb);
    assert!(connection.fail(stale, TestFailure::ConnectionLost).is_ok());
    let current = open(&mut connection, TransportKind::Wireless);
    let expected_state = connection.state().clone();

    assert_eq!(
        connection.consent_granted(stale),
        Err(EventError::UnexpectedSession {
            current: Some(current),
            received: stale,
        })
    );
    assert_eq!(
        connection.projecting(stale),
        Err(EventError::UnexpectedSession {
            current: Some(current),
            received: stale,
        })
    );
    assert_eq!(
        connection.fail(stale, TestFailure::ConnectionLost),
        Err(EventError::UnexpectedSession {
            current: Some(current),
            received: stale,
        })
    );
    assert_eq!(
        connection.stop(stale),
        Err(EventError::UnexpectedSession {
            current: Some(current),
            received: stale,
        })
    );
    assert_eq!(connection.state(), &expected_state);
}

#[test]
fn events_without_an_active_session_are_rejected() {
    let mut connection = Connection::<TestFailure>::new();
    let stale = SessionId::new(1);

    assert_eq!(
        connection.stop(stale),
        Err(EventError::UnexpectedSession {
            current: None,
            received: stale,
        })
    );
    assert_eq!(connection.state(), &ConnectionState::Idle);
}
