// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use librehup_aap_protocol::{Identity, Setup};
use rustls::ClientConnection;
use rustls::pki_types::{ServerName, TrustAnchor, UnixTime};
use webpki::{EndEntityCert, KeyUsage, VerifiedPath, anchor_from_trusted_cert};

use super::support::{TestResult, client_config, complete_tls, expect_failure, negotiate};

const RECEIVER_NAME: &str = "librehup.local";
const COMMON_NAME_ATTRIBUTE_PREFIX: &[u8] = &[
    0x31, 0x11, 0x30, 0x0f, 0x06, 0x03, 0x55, 0x04, 0x03, 0x0c, 0x08,
];
const COMMON_NAME: &[u8] = b"librehup";
const ORGANIZATION_ATTRIBUTE_PREFIX: &[u8] = &[
    0x31, 0x13, 0x30, 0x11, 0x06, 0x03, 0x55, 0x04, 0x0a, 0x0c, 0x0a,
];
const ORGANIZATION: &[u8] = b"CarService";
const P256_PUBLIC_KEY_INFO_PREFIX: &[u8] = &[
    0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a, 0x86, 0x48,
    0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00,
];
const UNCOMPRESSED_POINT: u8 = 0x04;
const P256_UNCOMPRESSED_POINT_OCTETS: usize = 65;
const SERIAL_NUMBER_MAX_OCTETS: usize = 20;
const REPORTED_DATES: [UnixTime; 4] = [
    START_OF_2000,
    END_OF_SIGNED_32_BIT_UNIX_TIME,
    START_OF_2050,
    START_OF_3000,
];
const START_OF_2000: UnixTime = UnixTime::since_unix_epoch(Duration::from_hours(262_968));
const END_OF_SIGNED_32_BIT_UNIX_TIME: UnixTime =
    UnixTime::since_unix_epoch(Duration::from_secs(1 << 31));
const START_OF_2050: UnixTime = UnixTime::since_unix_epoch(Duration::from_hours(701_280));
const START_OF_3000: UnixTime = UnixTime::since_unix_epoch(Duration::from_hours(9_028_800));

fn verify_signed_by<'p>(
    certificate: &'p EndEntityCert<'p>,
    signer: &'p [TrustAnchor<'_>],
    time: UnixTime,
) -> Result<VerifiedPath<'p>, webpki::Error> {
    certificate.verify_for_usage(
        &[webpki::ring::ECDSA_P256_SHA256],
        signer,
        &[],
        time,
        KeyUsage::server_auth(),
        None,
        None,
    )
}

#[test]
fn generated_certificate_names_the_receiver_and_carries_a_p256_key() -> TestResult {
    let generated = Identity::generate()?;
    let certificate = EndEntityCert::try_from(generated.certificate())?;
    let anchor = anchor_from_trusted_cert(generated.certificate())?;

    let subject = [
        COMMON_NAME_ATTRIBUTE_PREFIX,
        COMMON_NAME,
        ORGANIZATION_ATTRIBUTE_PREFIX,
        ORGANIZATION,
    ]
    .concat();
    assert_eq!(*anchor.subject, *subject);
    assert_eq!(certificate.issuer(), certificate.subject());
    let (key_info_prefix, point) = anchor
        .subject_public_key_info
        .split_at(P256_PUBLIC_KEY_INFO_PREFIX.len());
    assert_eq!(key_info_prefix, P256_PUBLIC_KEY_INFO_PREFIX);
    assert_eq!(point.len(), P256_UNCOMPRESSED_POINT_OCTETS);
    assert_eq!(point[0], UNCOMPRESSED_POINT);
    Ok(())
}

#[test]
fn generated_certificate_is_self_signed_and_valid_on_every_reported_date() -> TestResult {
    let generated = Identity::generate()?;
    let certificate = EndEntityCert::try_from(generated.certificate())?;
    let anchors = [anchor_from_trusted_cert(generated.certificate())?];
    for time in REPORTED_DATES {
        let path = verify_signed_by(&certificate, &anchors, time)?;
        assert_eq!(path.intermediate_certificates().count(), 0);
    }

    let other = Identity::generate()?;
    let other_anchors = [anchor_from_trusted_cert(other.certificate())?];
    assert!(matches!(
        expect_failure(verify_signed_by(
            &certificate,
            &other_anchors,
            REPORTED_DATES[0]
        ))?,
        webpki::Error::InvalidSignatureForPublicKey
    ));
    Ok(())
}

#[test]
fn generated_certificate_is_valid_only_for_the_receiver_name() -> TestResult {
    let generated = Identity::generate()?;
    let certificate = EndEntityCert::try_from(generated.certificate())?;
    assert_eq!(
        certificate.valid_dns_names().collect::<Vec<_>>(),
        [RECEIVER_NAME]
    );
    certificate.verify_is_valid_for_subject_name(&ServerName::try_from(RECEIVER_NAME)?)?;
    assert!(matches!(
        expect_failure(
            certificate.verify_is_valid_for_subject_name(&ServerName::try_from("receiver.test")?)
        )?,
        webpki::Error::CertNotValidForName(_)
    ));
    Ok(())
}

#[test]
fn every_generated_identity_has_a_fresh_positive_serial_number_and_key() -> TestResult {
    let first = Identity::generate()?;
    let second = Identity::generate()?;
    let certificates = [
        EndEntityCert::try_from(first.certificate())?,
        EndEntityCert::try_from(second.certificate())?,
    ];
    for certificate in &certificates {
        let serial_number = certificate.serial();
        assert!(serial_number.len() <= SERIAL_NUMBER_MAX_OCTETS);
        assert!(serial_number[0] < 0x80);
        assert!(serial_number.iter().any(|octet| *octet != 0));
        if let [0, second, ..] = serial_number {
            assert!(*second >= 0x80);
        }
    }
    let [first_certificate, second_certificate] = &certificates;
    assert_ne!(first_certificate.serial(), second_certificate.serial());
    assert_ne!(
        first_certificate.subject_public_key_info(),
        second_certificate.subject_public_key_info()
    );
    Ok(())
}

#[test]
fn generated_identity_completes_a_verified_tls12_handshake() -> TestResult {
    let generated = Identity::generate()?;
    let config = client_config(generated.certificate().clone())?;
    let server_name = ServerName::try_from(RECEIVER_NAME)?;
    let mut peer = ClientConnection::new(config, server_name)?;
    let mut setup = Setup::new(generated.identity())?;
    negotiate(&mut setup, usize::MAX)?;
    complete_tls(&mut setup, &mut peer, usize::MAX)?;
    Ok(())
}
