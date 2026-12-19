// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::io;
use std::iter::successors;

use librehup_aap_control::Error as ControlError;
use librehup_aap_media::NoVideoSink;
use librehup_aap_protocol::{LinkError, RouterError, SecurityError, SetupError};
use librehup_projection_api::{EventError, SessionId};

use crate::{CommandError, Error, Failure, VideoFailure};

type SessionError = Error<ControlError>;

fn tls() -> SecurityError {
    SecurityError::TlsRead(io::Error::other("the socket closed"))
}

fn setup() -> SetupError {
    SetupError::Security(tls())
}

fn refusal() -> EventError {
    EventError::UnexpectedSession {
        current: Some(SessionId::new(1)),
        received: SessionId::new(2),
    }
}

#[test]
fn a_wrapper_names_its_own_operation_and_returns_the_inner_error_as_source() {
    let Err(overflow) = u8::try_from(u16::MAX) else {
        panic!("u16::MAX fits into u8");
    };
    let control = || ControlError::TimestampOutOfRange(overflow);
    let router = || RouterError::<ControlError>::Link(LinkError::Security(tls()));
    let no_sink = || VideoFailure::NoSink(NoVideoSink);
    let failure = Failure::new(SessionError::Setup(setup()));
    let report = SessionError::FailureReport {
        failure: failure.clone(),
        refusal: refusal(),
    };
    let cases: [(&dyn StdError, String); 9] = [
        (&SessionError::Service(control()), control().to_string()),
        (&SessionError::Setup(setup()), setup().to_string()),
        (&SessionError::Router(router()), router().to_string()),
        (&SessionError::Video(no_sink()), no_sink().to_string()),
        (&no_sink(), NoVideoSink.to_string()),
        (&SessionError::Projection(refusal()), refusal().to_string()),
        (&report, failure.to_string()),
        (&CommandError::Failed(failure.clone()), failure.to_string()),
        (
            &librehup_aap_registry::Error::<ControlError>::Service(control()),
            control().to_string(),
        ),
    ];
    for (wrapper, inner) in cases {
        assert_eq!(
            wrapper.source().map(ToString::to_string),
            Some(inner.clone())
        );
        assert_ne!(wrapper.to_string(), inner);
    }
}

#[test]
fn a_failure_report_names_the_refusal_once_in_its_chain() {
    let report = SessionError::FailureReport {
        failure: Failure::new(SessionError::Setup(setup())),
        refusal: refusal(),
    };
    let refusal = refusal().to_string();
    let chain = successors(Some::<&(dyn StdError + 'static)>(&report), |&error| {
        error.source()
    });
    let mentions: usize = chain
        .map(|error| error.to_string().matches(&refusal).count())
        .sum();
    assert_eq!(mentions, 1);
}

#[test]
fn a_failure_shows_its_error_and_continues_with_the_cause_of_that_error() {
    let failure = Failure::new(SessionError::Setup(setup()));
    assert_eq!(failure.to_string(), failure.error().to_string());
    assert_eq!(
        failure.source().map(ToString::to_string),
        Some(setup().to_string())
    );
}

#[test]
fn a_connection_that_broke_during_setup_rejects_no_identity() {
    assert!(!SessionError::Setup(setup()).rejects_identity());
}

#[test]
fn a_reported_failure_rejects_the_identity_only_when_the_vehicle_refused_it() {
    let report = |error| SessionError::FailureReport {
        failure: Failure::new(error),
        refusal: refusal(),
    };
    let refused = SetupError::AuthenticationRejected { status: 1 };

    assert!(report(SessionError::Setup(refused)).rejects_identity());
    assert!(!report(SessionError::Setup(setup())).rejects_identity());
}
