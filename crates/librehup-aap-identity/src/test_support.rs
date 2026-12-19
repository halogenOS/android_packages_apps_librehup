// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use der::asn1::{BitString, GeneralizedTime, ObjectIdentifier, UtcTime};
use der::{Any, Encode};
use ring::rand::SystemRandom;
use ring::signature::{ECDSA_P256_SHA256_ASN1_SIGNING, EcdsaKeyPair, KeyPair};
use x509_cert::name::Name;
use x509_cert::serial_number::SerialNumber;
use x509_cert::spki::{AlgorithmIdentifierOwned, SubjectPublicKeyInfoOwned};
use x509_cert::time::{Time, Validity};
use x509_cert::{Certificate, TbsCertificate, Version};
use zeroize::Zeroizing;

use crate::aes256::DecryptError;
use crate::extract::{CertificateParseError, ExtractError, VerifyError};
use crate::metadata::MetadataError;
use crate::store::StoreError;
use crate::zip::ZipError;

const ECDSA_WITH_SHA256: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.10045.4.3.2");
const EC_PUBLIC_KEY: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.10045.2.1");
const PRIME256V1: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.10045.3.1.7");
pub(crate) const NOT_BEFORE_UNIX: u64 = 1_700_000_000;

#[derive(Debug)]
pub(crate) enum TestError {
    Der(der::Error),
    Crypto(ring::error::Unspecified),
    KeyRejected(ring::error::KeyRejected),
    Io(io::Error),
    Decrypt(DecryptError),
    Metadata(MetadataError),
    Zip(ZipError),
    Certificate(CertificateParseError),
    Verify(VerifyError),
    Extract(ExtractError),
    Store(StoreError),
}

impl Display for TestError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "test step failed: {}", self.inner())
    }
}

impl StdError for TestError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        Some(self.inner())
    }
}

impl TestError {
    fn inner(&self) -> &(dyn StdError + 'static) {
        match self {
            Self::Der(error) => error,
            Self::Crypto(error) => error,
            Self::KeyRejected(error) => error,
            Self::Io(error) => error,
            Self::Decrypt(error) => error,
            Self::Metadata(error) => error,
            Self::Zip(error) => error,
            Self::Certificate(error) => error,
            Self::Verify(error) => error,
            Self::Extract(error) => error,
            Self::Store(error) => error,
        }
    }
}

macro_rules! convert_into_test_error {
    ($($variant:ident($error:ty)),* $(,)?) => {
        $(impl From<$error> for TestError {
            fn from(error: $error) -> Self {
                Self::$variant(error)
            }
        })*
    };
}

convert_into_test_error!(
    Der(der::Error),
    Crypto(ring::error::Unspecified),
    KeyRejected(ring::error::KeyRejected),
    Io(io::Error),
    Decrypt(DecryptError),
    Metadata(MetadataError),
    Zip(ZipError),
    Certificate(CertificateParseError),
    Verify(VerifyError),
    Extract(ExtractError),
    Store(StoreError),
);

pub(crate) struct TestIdentity {
    pub(crate) certificate_der: Vec<u8>,
    pub(crate) private_key_pkcs8_der: Zeroizing<Vec<u8>>,
}

pub(crate) fn generate_test_identity(not_after_unix: u64) -> Result<TestIdentity, TestError> {
    let random = SystemRandom::new();
    let private_key = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &random)?;
    let key_pair = EcdsaKeyPair::from_pkcs8(
        &ECDSA_P256_SHA256_ASN1_SIGNING,
        private_key.as_ref(),
        &random,
    )?;
    let signature_algorithm = AlgorithmIdentifierOwned {
        oid: ECDSA_WITH_SHA256,
        parameters: None,
    };
    let tbs_certificate = TbsCertificate {
        version: Version::V3,
        serial_number: SerialNumber::new(&[1])?,
        signature: signature_algorithm.clone(),
        issuer: Name::default(),
        validity: Validity {
            not_before: Time::UtcTime(UtcTime::from_unix_duration(Duration::from_secs(
                NOT_BEFORE_UNIX,
            ))?),
            not_after: Time::GeneralTime(GeneralizedTime::from_unix_duration(
                Duration::from_secs(not_after_unix),
            )?),
        },
        subject: Name::default(),
        subject_public_key_info: SubjectPublicKeyInfoOwned {
            algorithm: AlgorithmIdentifierOwned {
                oid: EC_PUBLIC_KEY,
                parameters: Some(Any::encode_from(&PRIME256V1)?),
            },
            subject_public_key: BitString::from_bytes(key_pair.public_key().as_ref())?,
        },
        issuer_unique_id: None,
        subject_unique_id: None,
        extensions: None,
    };
    let signature = key_pair.sign(&random, &tbs_certificate.to_der()?)?;
    let certificate = Certificate {
        tbs_certificate,
        signature_algorithm,
        signature: BitString::from_bytes(signature.as_ref())?,
    };
    Ok(TestIdentity {
        certificate_der: certificate.to_der()?,
        private_key_pkcs8_der: Zeroizing::new(private_key.as_ref().to_vec()),
    })
}

pub(crate) struct ScratchDirectory {
    path: PathBuf,
}

impl ScratchDirectory {
    pub(crate) fn new(test: &str) -> Result<Self, io::Error> {
        let path = std::env::temp_dir().join(format!(
            "librehup-aap-identity-{test}-{}",
            std::process::id()
        ));
        match std::fs::remove_dir_all(&path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
        std::fs::create_dir_all(&path)?;
        Ok(Self { path })
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for ScratchDirectory {
    fn drop(&mut self) {
        if let Err(error) = std::fs::remove_dir_all(&self.path) {
            eprintln!("cannot remove {}: {error}", self.path.display());
        }
    }
}
