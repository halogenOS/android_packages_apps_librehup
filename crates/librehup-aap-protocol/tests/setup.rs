// SPDX-License-Identifier: GPL-3.0-only
#[path = "setup/identity.rs"]
mod identity;
#[path = "setup/link.rs"]
mod link;
#[path = "setup/rejection.rs"]
mod rejection;
#[path = "router/mod.rs"]
mod router;
mod support;

use std::error::Error as _;
use std::fmt::Write as _;

use librehup_aap_protocol::{Identity, SetupError, SetupEvent};
use rustls::pki_types::{CertificateDer, PrivatePkcs8KeyDer};
use support::{
    TestResult, complete_tls, decode_messages, encrypted_fragments, encrypted_message,
    expect_failure, finished_with_authentication, hex, identity_fixture, negotiate,
    plaintext_message, receive_chunks, setup_with_peer, setup_with_resuming_peer, version_request,
};

#[test]
fn every_supported_minor_version_is_negotiated() -> TestResult {
    for minor in 0..=7 {
        let (mut setup, _peer) = setup_with_peer()?;
        let events = setup.receive(&version_request(1, minor)?)?;
        assert_eq!(events, [SetupEvent::VersionNegotiated { major: 1, minor }]);
        let responses = decode_messages(&setup.take_output())?;
        assert_eq!(responses.len(), 1);
        assert_eq!(responses[0].id(), 2);
        assert_eq!(responses[0].body(), [0, 1, 0, minor.to_be_bytes()[1], 0, 0]);
    }
    Ok(())
}

#[test]
fn unsupported_major_versions_receive_a_failure_response() -> TestResult {
    for major in [0, 2, u16::MAX] {
        let (mut setup, _peer) = setup_with_peer()?;
        let error = expect_failure(setup.receive(&version_request(major, 7)?))?;
        assert!(matches!(
            error,
            SetupError::UnsupportedMajorVersion { received } if received == major
        ));
        let responses = decode_messages(&setup.take_output())?;
        assert_eq!(responses.len(), 1);
        assert_eq!(responses[0].body(), [0, 1, 0, 7, 0xff, 0xff]);
    }
    Ok(())
}

#[test]
fn unsupported_minor_versions_receive_a_failure_response() -> TestResult {
    for minor in [8, u16::MAX] {
        let (mut setup, _peer) = setup_with_peer()?;
        let error = expect_failure(setup.receive(&version_request(1, minor)?))?;
        assert!(matches!(
            error,
            SetupError::UnsupportedMinorVersion { received } if received == minor
        ));
        let responses = decode_messages(&setup.take_output())?;
        assert_eq!(responses.len(), 1);
        assert_eq!(responses[0].body(), [0, 1, 0, 7, 0xff, 0xff]);
    }
    Ok(())
}

#[test]
fn malformed_version_requests_are_rejected() -> TestResult {
    for length in [0, 2, 3, 5] {
        let (mut setup, _peer) = setup_with_peer()?;
        let body = vec![0; length];
        let request = plaintext_message(0, 1, &body)?;
        let error = expect_failure(setup.receive(&request))?;
        assert!(matches!(
            error,
            SetupError::InvalidVersionRequestLength { actual } if actual == length
        ));
    }
    Ok(())
}

#[test]
fn fragmented_and_coalesced_tls12_handshakes_authenticate() -> TestResult {
    for chunk_size in [1, 7, usize::MAX] {
        let (mut setup, mut peer) = setup_with_peer()?;
        negotiate(&mut setup, chunk_size)?;
        complete_tls(&mut setup, &mut peer, chunk_size)?;
        assert_eq!(setup.receive(&[])?, []);

        let authentication = encrypted_message(&mut peer, 0, 4, &[8, 0])?;
        let events = receive_chunks(&mut setup, &authentication, chunk_size)?;
        assert_eq!(events, [SetupEvent::ReadyForDiscovery]);
    }
    Ok(())
}

#[test]
fn tls_expansion_does_not_change_the_plaintext_fragment_total() -> TestResult {
    let (mut setup, mut peer) = setup_with_peer()?;
    negotiate(&mut setup, usize::MAX)?;
    complete_tls(&mut setup, &mut peer, usize::MAX)?;
    let authentication = encrypted_fragments(&mut peer, 0, 4, &[8, 0], 8, 4)?;
    let events = receive_chunks(&mut setup, &authentication, usize::MAX)?;
    assert_eq!(events, [SetupEvent::ReadyForDiscovery]);
    Ok(())
}

#[test]
fn decrypted_fragment_lengths_are_checked_against_the_declared_total() -> TestResult {
    let (mut setup, mut peer) = setup_with_peer()?;
    negotiate(&mut setup, usize::MAX)?;
    complete_tls(&mut setup, &mut peer, usize::MAX)?;
    let authentication = encrypted_fragments(&mut peer, 0, 4, &[8, 0], 8, 5)?;
    assert!(matches!(
        expect_failure(setup.receive(&authentication))?,
        SetupError::Framing(librehup_aap_protocol::Error::LastFragmentLengthMismatch {
            channel: 0,
            declared: 5,
            actual: 4,
        })
    ));
    Ok(())
}

#[test]
fn application_data_coalesced_with_finished_is_terminal() -> TestResult {
    let (mut setup, mut peer) = setup_with_resuming_peer()?;
    negotiate(&mut setup, usize::MAX)?;
    let handshake = finished_with_authentication(&mut setup, &mut peer)?;
    assert!(matches!(
        expect_failure(setup.receive(&handshake))?,
        SetupError::ApplicationDataDuringHandshake
    ));
    assert!(matches!(
        expect_failure(setup.receive(&[]))?,
        SetupError::SetupFailed
    ));
    Ok(())
}

#[test]
fn malformed_and_out_of_order_handshakes_are_rejected() -> TestResult {
    let (mut setup, _peer) = setup_with_peer()?;
    let early = plaintext_message(0, 3, &[1])?;
    let error = expect_failure(setup.receive(&early))?;
    assert!(matches!(
        error,
        SetupError::UnexpectedMessage {
            expected: 1,
            received: 3
        }
    ));

    let (mut setup, _peer) = setup_with_peer()?;
    negotiate(&mut setup, usize::MAX)?;
    let empty = plaintext_message(0, 3, &[])?;
    assert!(matches!(
        expect_failure(setup.receive(&empty))?,
        SetupError::EmptyTlsHandshake
    ));

    let (mut setup, _peer) = setup_with_peer()?;
    negotiate(&mut setup, usize::MAX)?;
    let malformed = plaintext_message(0, 3, &[0xff; 16])?;
    assert!(matches!(
        expect_failure(setup.receive(&malformed))?,
        SetupError::Security(librehup_aap_protocol::SecurityError::TlsProcess(_))
    ));
    Ok(())
}

#[test]
fn skipped_authentication_is_terminal() -> TestResult {
    let (mut setup, _peer) = setup_with_peer()?;
    negotiate(&mut setup, usize::MAX)?;
    let authentication = plaintext_message(0, 4, &[8, 0])?;
    assert!(matches!(
        expect_failure(setup.receive(&authentication))?,
        SetupError::AuthenticationBeforeTls
    ));
    assert!(matches!(
        expect_failure(setup.receive(&version_request(1, 7)?))?,
        SetupError::SetupFailed
    ));
    Ok(())
}

#[test]
fn a_plaintext_authentication_status_completes_a_tls_session() -> TestResult {
    let (mut setup, mut peer) = setup_with_peer()?;
    negotiate(&mut setup, usize::MAX)?;
    complete_tls(&mut setup, &mut peer, usize::MAX)?;
    let authentication = plaintext_message(0, 4, &[8, 0])?;
    assert_eq!(
        setup.receive(&authentication)?,
        [SetupEvent::ReadyForDiscovery]
    );
    Ok(())
}

#[test]
fn plaintext_service_traffic_is_rejected_before_authentication() -> TestResult {
    let (mut setup, _peer) = setup_with_peer()?;
    let service = plaintext_message(1, 0, &[1, 2, 3])?;
    assert!(matches!(
        expect_failure(setup.receive(&service))?,
        SetupError::PlaintextServiceTraffic { channel: 1 }
    ));
    Ok(())
}

#[test]
fn encrypted_service_traffic_is_rejected_before_authentication() -> TestResult {
    let (mut setup, mut peer) = setup_with_peer()?;
    negotiate(&mut setup, usize::MAX)?;
    complete_tls(&mut setup, &mut peer, usize::MAX)?;
    let service = encrypted_message(&mut peer, 1, 0, &[1, 2, 3])?;
    assert!(matches!(
        expect_failure(setup.receive(&service))?,
        SetupError::ServiceTrafficBeforeAuthentication { channel: 1 }
    ));
    Ok(())
}

#[test]
fn missing_malformed_and_rejected_authentication_statuses_fail() -> TestResult {
    for body in [&[][..], &[8][..]] {
        let (mut setup, mut peer) = setup_with_peer()?;
        negotiate(&mut setup, usize::MAX)?;
        complete_tls(&mut setup, &mut peer, usize::MAX)?;
        let authentication = encrypted_message(&mut peer, 0, 4, body)?;
        let error = expect_failure(setup.receive(&authentication))?;
        if body.is_empty() {
            assert!(matches!(error, SetupError::MissingAuthenticationStatus));
        } else {
            assert!(matches!(error, SetupError::DecodeAuthenticationStatus(_)));
        }
    }

    let (mut setup, mut peer) = setup_with_peer()?;
    negotiate(&mut setup, usize::MAX)?;
    complete_tls(&mut setup, &mut peer, usize::MAX)?;
    let rejected = encrypted_message(&mut peer, 0, 4, &[8, 1])?;
    assert!(matches!(
        expect_failure(setup.receive(&rejected))?,
        SetupError::AuthenticationRejected { status: 1 }
    ));
    Ok(())
}

#[test]
fn identity_debug_and_errors_do_not_expose_material() -> TestResult {
    let (identity, certificate) = identity_fixture()?;
    let debug = format!("{identity:?}");
    assert!(!debug.contains("CarService"));
    assert!(!debug.contains(&hex(certificate.as_ref())));
    assert!(!debug.contains(&hex(support::PRIVATE_KEY)));
    assert!(!debug.contains(&format!("{:?}", certificate.as_ref())));
    assert!(!debug.contains(&format!("{:?}", support::PRIVATE_KEY)));

    let Err(error) = Identity::from_der(
        CertificateDer::from(b"certificate-sensitive-marker".to_vec()),
        PrivatePkcs8KeyDer::from(b"private-key-sensitive-marker".to_vec()),
    ) else {
        return Err(support::TestError::ExpectedFailure);
    };
    let mut diagnostics = format!("{error:?} {error}");
    let mut source = error.source();
    while let Some(current) = source {
        let _formatted = write!(diagnostics, "{current:?} {current}");
        source = current.source();
    }
    assert!(!diagnostics.contains("certificate-sensitive-marker"));
    assert!(!diagnostics.contains("private-key-sensitive-marker"));
    Ok(())
}
