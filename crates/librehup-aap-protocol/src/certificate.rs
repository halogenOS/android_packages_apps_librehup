// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use ring::rand::{SecureRandom, SystemRandom};
use ring::signature::{ECDSA_P256_SHA256_ASN1_SIGNING, EcdsaKeyPair, KeyPair};
use rustls::pki_types::{CertificateDer, PrivatePkcs8KeyDer};

use crate::CertificateError;
use crate::der::{CalendarDate, ContextTag, Der, Ia5String, ObjectIdentifier};

const ECDSA_WITH_SHA256: ObjectIdentifier = ObjectIdentifier::new(&[1, 2, 840, 10045, 4, 3, 2]);
const EC_PUBLIC_KEY: ObjectIdentifier = ObjectIdentifier::new(&[1, 2, 840, 10045, 2, 1]);
const PRIME256V1: ObjectIdentifier = ObjectIdentifier::new(&[1, 2, 840, 10045, 3, 1, 7]);
const COMMON_NAME: ObjectIdentifier = ObjectIdentifier::new(&[2, 5, 4, 3]);
const ORGANIZATION_NAME: ObjectIdentifier = ObjectIdentifier::new(&[2, 5, 4, 10]);
const SUBJECT_ALT_NAME: ObjectIdentifier = ObjectIdentifier::new(&[2, 5, 29, 17]);
const VERSION_TAG: ContextTag = ContextTag::new(0);
const EXTENSIONS_TAG: ContextTag = ContextTag::new(3);
const VERSION_3: &[u8] = &[2];
const DNS_NAME_TAG: ContextTag = ContextTag::new(2);
const SERIAL_NUMBER_OCTETS: usize = 16;
const UTC_TIME_YEARS: std::ops::RangeInclusive<u16> = 1950..=2049;
const NOT_BEFORE: CalendarDate = CalendarDate::new(1975, 1, 1);
const NOT_AFTER: CalendarDate = CalendarDate::new(4096, 1, 1);

pub(crate) struct CertificateSubject {
    pub(crate) common_name: &'static str,
    pub(crate) organization: &'static str,
    pub(crate) dns_name: Ia5String,
}

pub(crate) struct SelfSignedCertificate {
    pub(crate) certificate: CertificateDer<'static>,
    pub(crate) private_key: PrivatePkcs8KeyDer<'static>,
}

pub(crate) fn generate_self_signed_certificate(
    subject: &CertificateSubject,
) -> Result<SelfSignedCertificate, CertificateError> {
    let random = SystemRandom::new();
    let private_key = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &random)
        .map_err(CertificateError::GenerateKey)?;
    let key_pair = EcdsaKeyPair::from_pkcs8(
        &ECDSA_P256_SHA256_ASN1_SIGNING,
        private_key.as_ref(),
        &random,
    )
    .map_err(CertificateError::LoadKey)?;
    let serial_number = generate_serial_number(&random)?;
    let to_be_signed = encode_to_be_signed(subject, &serial_number, key_pair.public_key().as_ref())
        .map_err(CertificateError::EncodeToBeSigned)?;
    let signature = key_pair
        .sign(&random, &to_be_signed)
        .map_err(CertificateError::Sign)?;
    let certificate = Der::Sequence(vec![
        Der::Encoded(&to_be_signed),
        signature_algorithm(),
        Der::BitString(signature.as_ref()),
    ])
    .encode()
    .map_err(CertificateError::EncodeCertificate)?;
    Ok(SelfSignedCertificate {
        certificate: CertificateDer::from(certificate),
        private_key: PrivatePkcs8KeyDer::from(private_key.as_ref().to_vec()),
    })
}

fn generate_serial_number(
    random: &SystemRandom,
) -> Result<[u8; SERIAL_NUMBER_OCTETS], CertificateError> {
    let mut serial_number = [0; SERIAL_NUMBER_OCTETS];
    while serial_number.iter().all(|octet| *octet == 0) {
        random
            .fill(&mut serial_number)
            .map_err(CertificateError::GenerateSerialNumber)?;
    }
    Ok(serial_number)
}

fn encode_to_be_signed(
    subject: &CertificateSubject,
    serial_number: &[u8],
    public_key: &[u8],
) -> Result<Vec<u8>, std::num::TryFromIntError> {
    Der::Sequence(vec![
        Der::Explicit(&VERSION_TAG, Box::new(Der::UnsignedInteger(VERSION_3))),
        Der::UnsignedInteger(serial_number),
        signature_algorithm(),
        name(subject),
        Der::Sequence(vec![validity_time(&NOT_BEFORE), validity_time(&NOT_AFTER)]),
        name(subject),
        Der::Sequence(vec![
            Der::Sequence(vec![
                Der::ObjectIdentifier(&EC_PUBLIC_KEY),
                Der::ObjectIdentifier(&PRIME256V1),
            ]),
            Der::BitString(public_key),
        ]),
        Der::Explicit(
            &EXTENSIONS_TAG,
            Box::new(Der::Sequence(vec![subject_alt_name(&subject.dns_name)])),
        ),
    ])
    .encode()
}

fn signature_algorithm() -> Der<'static> {
    Der::Sequence(vec![Der::ObjectIdentifier(&ECDSA_WITH_SHA256)])
}

fn name(subject: &CertificateSubject) -> Der<'_> {
    Der::Sequence(vec![
        relative_distinguished_name(&COMMON_NAME, subject.common_name),
        relative_distinguished_name(&ORGANIZATION_NAME, subject.organization),
    ])
}

fn relative_distinguished_name<'a>(attribute: &'a ObjectIdentifier, value: &'a str) -> Der<'a> {
    Der::SetOf(vec![Der::Sequence(vec![
        Der::ObjectIdentifier(attribute),
        Der::Utf8String(value),
    ])])
}

fn validity_time(date: &CalendarDate) -> Der<'_> {
    if UTC_TIME_YEARS.contains(&date.year()) {
        Der::UtcTime(date)
    } else {
        Der::GeneralizedTime(date)
    }
}

fn subject_alt_name(dns_name: &Ia5String) -> Der<'_> {
    Der::Sequence(vec![
        Der::ObjectIdentifier(&SUBJECT_ALT_NAME),
        Der::OctetStringOf(Box::new(Der::Sequence(vec![Der::ImplicitIa5String(
            &DNS_NAME_TAG,
            dns_name,
        )]))),
    ])
}
