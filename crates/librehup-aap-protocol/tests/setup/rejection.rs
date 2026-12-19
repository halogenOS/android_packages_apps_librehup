// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::io::{Error as IoError, ErrorKind};

use librehup_aap_protocol::{SecurityError, Setup, SetupError};
use rustls::internal::msgs::enums::AlertLevel;
use rustls::pki_types::ServerName;
use rustls::{AlertDescription, ClientConnection, ContentType, ProtocolVersion};

use super::support::{
    TestResult, client_config, complete_tls, decode_messages, encrypted_message, expect_failure,
    identity_fixture, negotiate, plaintext_message,
};

fn handshake_with_a_vehicle_that_refuses_the_certificate() -> TestResult<SetupError> {
    let (identity, offered) = identity_fixture()?;
    let mut setup = Setup::new(&identity)?;
    let mut vehicle = ClientConnection::new(
        client_config(offered)?,
        ServerName::try_from("another-receiver.test")?,
    )?;
    negotiate(&mut setup, usize::MAX)?;
    let hello = written_records(&mut vehicle)?;
    assert_eq!(setup.receive(&plaintext_message(0, 3, &hello)?)?, []);
    for message in decode_messages(&setup.take_output())? {
        let mut records = message.body();
        while !records.is_empty() {
            assert!(vehicle.read_tls(&mut records)? > 0);
        }
    }
    assert!(vehicle.process_new_packets().is_err());
    let alert = written_records(&mut vehicle)?;
    expect_failure(setup.receive(&plaintext_message(0, 3, &alert)?))
}

fn handshake_answered_with(alert: AlertDescription) -> TestResult<SetupError> {
    let (identity, offered) = identity_fixture()?;
    let mut setup = Setup::new(&identity)?;
    let mut vehicle = ClientConnection::new(
        client_config(offered)?,
        ServerName::try_from("receiver.test")?,
    )?;
    negotiate(&mut setup, usize::MAX)?;
    let hello = written_records(&mut vehicle)?;
    assert_eq!(setup.receive(&plaintext_message(0, 3, &hello)?)?, []);
    assert_ne!(decode_messages(&setup.take_output())?, []);
    expect_failure(setup.receive(&plaintext_message(0, 3, &fatal_alert_record(alert)?)?))
}

fn fatal_alert_record(alert: AlertDescription) -> TestResult<Vec<u8>> {
    let body = [u8::from(AlertLevel::Fatal), u8::from(alert)];
    let length = u16::try_from(body.len())?.to_be_bytes();
    Ok([u8::from(ContentType::Alert)]
        .into_iter()
        .chain(u16::from(ProtocolVersion::TLSv1_2).to_be_bytes())
        .chain(length)
        .chain(body)
        .collect())
}

fn written_records(vehicle: &mut ClientConnection) -> TestResult<Vec<u8>> {
    let mut records = Vec::new();
    while vehicle.wants_write() {
        assert!(vehicle.write_tls(&mut records)? > 0);
    }
    Ok(records)
}

fn security(error: SecurityError) -> SetupError {
    SetupError::Security(error)
}

fn received(alert: AlertDescription) -> SetupError {
    security(SecurityError::TlsProcess(rustls::Error::AlertReceived(
        alert,
    )))
}

#[test]
fn a_vehicle_that_refuses_the_certificate_in_the_handshake_rejects_the_identity() -> TestResult {
    let error = handshake_with_a_vehicle_that_refuses_the_certificate()?;

    assert!(
        matches!(
            error,
            SetupError::Security(SecurityError::TlsProcess(rustls::Error::AlertReceived(_)))
        ),
        "{error:?}"
    );
    assert!(error.rejects_identity(), "{error:?}");
    Ok(())
}

#[test]
fn every_alert_that_refuses_the_certificate_rejects_the_identity() -> TestResult {
    for alert in [
        AlertDescription::BadCertificate,
        AlertDescription::UnsupportedCertificate,
        AlertDescription::CertificateRevoked,
        AlertDescription::CertificateExpired,
        AlertDescription::CertificateUnknown,
        AlertDescription::UnknownCA,
    ] {
        let error = handshake_answered_with(alert)?;

        assert!(
            matches!(
                error,
                SetupError::Security(SecurityError::TlsProcess(rustls::Error::AlertReceived(
                    received
                ))) if received == alert
            ),
            "{error:?}"
        );
        assert!(error.rejects_identity(), "{error:?}");
    }
    Ok(())
}

#[test]
fn a_vehicle_that_denies_access_after_accepting_the_certificate_rejects_no_identity() -> TestResult
{
    let error = handshake_answered_with(AlertDescription::AccessDenied)?;

    assert!(
        matches!(
            error,
            SetupError::Security(SecurityError::TlsProcess(rustls::Error::AlertReceived(
                AlertDescription::AccessDenied
            )))
        ),
        "{error:?}"
    );
    assert!(!error.rejects_identity(), "{error:?}");
    Ok(())
}

#[test]
fn a_vehicle_that_reports_a_failed_authentication_rejects_the_identity() -> TestResult {
    let (identity, certificate) = identity_fixture()?;
    let mut setup = Setup::new(&identity)?;
    let mut vehicle = ClientConnection::new(
        client_config(certificate)?,
        ServerName::try_from("receiver.test")?,
    )?;
    negotiate(&mut setup, usize::MAX)?;
    complete_tls(&mut setup, &mut vehicle, usize::MAX)?;
    let failed = encrypted_message(&mut vehicle, 0, 4, &[8, 1])?;

    assert!(expect_failure(setup.receive(&failed))?.rejects_identity());
    Ok(())
}

#[test]
fn a_damaged_handshake_rejects_no_identity() -> TestResult {
    let mut setup = Setup::new(&identity_fixture()?.0)?;
    negotiate(&mut setup, usize::MAX)?;

    let error = expect_failure(setup.receive(&plaintext_message(0, 3, &[0xff; 16])?))?;

    assert!(matches!(
        error,
        SetupError::Security(SecurityError::TlsProcess(_))
    ));
    assert!(!error.rejects_identity());
    Ok(())
}

#[test]
fn a_broken_connection_and_alerts_about_other_things_reject_no_identity() {
    let errors = [
        security(SecurityError::TlsRead(IoError::from(
            ErrorKind::UnexpectedEof,
        ))),
        security(SecurityError::TlsWrite(IoError::from(
            ErrorKind::BrokenPipe,
        ))),
        security(SecurityError::TlsPlaintextRead(IoError::from(
            ErrorKind::UnexpectedEof,
        ))),
        security(SecurityError::TlsProcess(rustls::Error::DecryptError)),
        received(AlertDescription::CloseNotify),
        received(AlertDescription::DecodeError),
        received(AlertDescription::HandshakeFailure),
        received(AlertDescription::InternalError),
        SetupError::EmptyTlsHandshake,
        SetupError::MissingAuthenticationStatus,
    ];

    for error in errors {
        assert!(!error.rejects_identity(), "{error:?}");
    }
}
