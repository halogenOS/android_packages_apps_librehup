// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::io;
use std::time::Duration;

use librehup_aap_protocol::Identity;
use librehup_aap_session::{Config, Session, VideoOffer};
use librehup_aap_vehicle_services::{VehicleServiceError, vehicle_services};
use librehup_projection_api::{
    ProjectionSession, SessionId, Transport, TransportId, TransportKind,
};
use librehup_projection_core::Connection;
use librehup_vehicle_data::vehicle_data_flow;

use crate::IoOperation;

type Failure = librehup_aap_session::Failure<VehicleServiceError>;
type CommandError = librehup_aap_session::CommandError<VehicleServiceError>;
type CommandFailure = crate::CommandFailure<VehicleServiceError>;
type DriveError = crate::DriveError<VehicleServiceError>;

pub(super) fn failure() -> Failure {
    let generated = Identity::generate().unwrap_or_else(|error| panic!("{error}"));
    let id = SessionId::new(1);
    let mut projection = Connection::new();
    let transport = Transport::new(TransportId::new("usb"), TransportKind::Usb);
    projection
        .open_assigned(transport, id)
        .unwrap_or_else(|error| panic!("{error}"));
    projection
        .consent_granted(id)
        .unwrap_or_else(|error| panic!("{error}"));
    let config = Config::new(
        "phone",
        "installation",
        VideoOffer::every().collect(),
        vehicle_services(vehicle_data_flow().0),
    )
    .unwrap_or_else(|error| panic!("{error}"));
    let mut session = Session::new(generated.identity(), config, projection, id, || 0)
        .unwrap_or_else(|error| panic!("{error}"));
    let Err(failure) = session.receive(&[0xff; 8], Duration::ZERO) else {
        panic!("the session accepted bytes with unknown frame flags");
    };
    failure
}

fn closed() -> io::Error {
    io::Error::other("the descriptor is closed")
}

fn cancel() -> DriveError {
    DriveError::io(IoOperation::CancelRead, closed())
}

#[test]
fn a_wrapper_names_its_own_operation_and_returns_the_inner_error_as_source() {
    let failure = failure();
    let command = || CommandError::Failed(failure.clone());
    let session = || DriveError::Session(failure.clone());
    let cases: [(&dyn StdError, String); 4] = [
        (&CommandFailure::Session(command()), command().to_string()),
        (&session(), failure.to_string()),
        (
            &DriveError::io(IoOperation::Read, closed()),
            closed().to_string(),
        ),
        (
            &DriveError::combine(session(), cancel()),
            session().to_string(),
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
fn a_combined_error_writes_the_later_failure_and_its_cause_once() {
    let session = DriveError::Session(failure());
    let text = DriveError::combine(DriveError::Session(failure()), cancel()).to_string();
    assert!(!text.contains(&session.to_string()));
    for later in [cancel().to_string(), closed().to_string()] {
        assert_eq!(text.matches(&later).count(), 1);
    }
}

#[test]
fn a_session_is_gone_once_it_ended_or_its_driver_stopped() {
    let gone = |failure: CommandFailure| failure.is_session_gone();

    assert!(gone(CommandFailure::DriverStopped));
    assert!(gone(CommandFailure::Session(CommandError::SessionEnded)));
    assert!(!gone(CommandFailure::Session(CommandError::Failed(
        failure()
    ))));
}
