// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Debug, Display, Formatter};
use std::fs::File;
use std::io::{self, Write};
use std::path::Path;

use der::Decode;
use librehup_aap_protocol::SetupError;
use ring::digest::{Context, SHA256};
use x509_cert::Certificate;
use zeroize::Zeroizing;

use crate::tls_identity::validate_tls_identity;
use crate::zip::{ZipArchive, ZipError};

mod dex;

const MAX_DEX_BYTES: usize = 64 * 1024 * 1024;

#[derive(Debug)]
pub enum CertificateParseError {
    Decode(der::Error),
}

impl Display for CertificateParseError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Decode(_) => formatter.write_str("cannot decode the X.509 certificate"),
        }
    }
}

impl StdError for CertificateParseError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Decode(error) => Some(error),
        }
    }
}

#[derive(Debug)]
pub enum VerifyError {
    Open(io::Error),
    ReadMetadata(io::Error),
    Read(io::Error),
    SizeMismatch { expected: u64, actual: u64 },
    DigestMismatch,
}

impl Display for VerifyError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Open(_) => formatter.write_str("cannot open the downloaded file"),
            Self::ReadMetadata(_) => {
                formatter.write_str("cannot read the size of the downloaded file")
            }
            Self::Read(_) => formatter.write_str("cannot read the downloaded file"),
            Self::SizeMismatch { expected, actual } => write!(
                formatter,
                "the downloaded file holds {actual} bytes instead of {expected}"
            ),
            Self::DigestMismatch => {
                formatter.write_str("the SHA-256 of the downloaded file does not match")
            }
        }
    }
}

impl StdError for VerifyError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Open(error) | Self::ReadMetadata(error) | Self::Read(error) => Some(error),
            Self::SizeMismatch { .. } | Self::DigestMismatch => None,
        }
    }
}

#[derive(Debug)]
pub enum ExtractError {
    OpenApk(io::Error),
    Archive(ZipError),
    UnsupportedArchive,
    InvalidIdentity(SetupError),
    Certificate(CertificateParseError),
}

impl Display for ExtractError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::OpenApk(_) => formatter.write_str("cannot open the APK"),
            Self::Archive(_) => formatter.write_str("cannot read the APK as a ZIP archive"),
            Self::UnsupportedArchive => {
                formatter.write_str("the APK holds no identity this receiver can extract")
            }
            Self::InvalidIdentity(_) => {
                formatter.write_str("the certificate and private key do not form a TLS identity")
            }
            Self::Certificate(_) => formatter.write_str("cannot read the certificate expiry"),
        }
    }
}

impl StdError for ExtractError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::OpenApk(error) => Some(error),
            Self::Archive(error) => Some(error),
            Self::UnsupportedArchive => None,
            Self::InvalidIdentity(error) => Some(error),
            Self::Certificate(error) => Some(error),
        }
    }
}

pub struct ExtractedIdentity {
    certificate_der: Vec<u8>,
    private_key_pkcs8_der: Zeroizing<Vec<u8>>,
    not_after_unix: u64,
}

impl ExtractedIdentity {
    /// # Errors
    /// Rejects material that does not form a TLS server identity and certificates whose expiry
    /// cannot be read.
    pub fn new(
        certificate_der: Vec<u8>,
        private_key_pkcs8_der: Zeroizing<Vec<u8>>,
    ) -> Result<Self, ExtractError> {
        validate_tls_identity(&certificate_der, &private_key_pkcs8_der)
            .map_err(ExtractError::InvalidIdentity)?;
        let not_after_unix =
            certificate_not_after_unix(&certificate_der).map_err(ExtractError::Certificate)?;
        Ok(Self {
            certificate_der,
            private_key_pkcs8_der,
            not_after_unix,
        })
    }

    #[must_use]
    pub fn certificate_der(&self) -> &[u8] {
        &self.certificate_der
    }

    #[must_use]
    pub fn private_key_pkcs8_der(&self) -> &[u8] {
        &self.private_key_pkcs8_der
    }

    #[must_use]
    pub const fn not_after_unix(&self) -> u64 {
        self.not_after_unix
    }
}

impl Debug for ExtractedIdentity {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ExtractedIdentity")
            .field("certificate_der_bytes", &self.certificate_der.len())
            .field("private_key_pkcs8_der", &"<redacted>")
            .field("not_after_unix", &self.not_after_unix)
            .finish()
    }
}

/// # Errors
/// Rejects data that is not a DER X.509 certificate.
pub fn certificate_not_after_unix(cert_der: &[u8]) -> Result<u64, CertificateParseError> {
    let certificate = Certificate::from_der(cert_der).map_err(CertificateParseError::Decode)?;
    Ok(certificate
        .tbs_certificate
        .validity
        .not_after
        .to_unix_duration()
        .as_secs())
}

/// # Errors
/// Returns read failures and any size or digest mismatch.
pub fn verify_file_sha256(
    path: &Path,
    expected_sha256: &[u8; 32],
    expected_size: u64,
) -> Result<(), VerifyError> {
    let mut file = File::open(path).map_err(VerifyError::Open)?;
    let size = file.metadata().map_err(VerifyError::ReadMetadata)?.len();
    if size != expected_size {
        return Err(VerifyError::SizeMismatch {
            expected: expected_size,
            actual: size,
        });
    }
    let mut digest = Sha256Writer(Context::new(&SHA256));
    let hashed = io::copy(&mut file, &mut digest).map_err(VerifyError::Read)?;
    if hashed != expected_size {
        return Err(VerifyError::SizeMismatch {
            expected: expected_size,
            actual: hashed,
        });
    }
    if digest.0.finish().as_ref() != expected_sha256 {
        return Err(VerifyError::DigestMismatch);
    }
    Ok(())
}

struct Sha256Writer(Context);

impl Write for Sha256Writer {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.update(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// # Errors
/// Returns failures to open or read the APK, or [`ExtractError::UnsupportedArchive`] when no
/// DEX entry holds a valid projection TLS identity.
pub fn extract_from_apk_file(path: &Path) -> Result<ExtractedIdentity, ExtractError> {
    let apk = File::open(path).map_err(ExtractError::OpenApk)?;
    let mut archive = ZipArchive::open(apk).map_err(ExtractError::Archive)?;
    let mut dex_entries: Vec<(u32, String)> = archive
        .entry_names()
        .filter_map(|name| dex_entry_order(name).map(|order| (order, name.to_owned())))
        .collect();
    dex_entries.sort_unstable_by_key(|(order, _)| *order);
    for (_, name) in dex_entries {
        let dex_bytes = archive
            .read_entry(&name, MAX_DEX_BYTES)
            .map_err(ExtractError::Archive)?;
        match dex::extract_from_dex(&dex_bytes) {
            Ok(identity) => return Ok(identity),
            Err(ExtractError::UnsupportedArchive) => {}
            Err(error) => return Err(error),
        }
    }
    Err(ExtractError::UnsupportedArchive)
}

/// # Errors
/// Returns [`ExtractError::UnsupportedArchive`] when the DEX image holds no valid projection
/// TLS identity.
pub fn extract_from_dex(dex_bytes: &[u8]) -> Result<ExtractedIdentity, ExtractError> {
    dex::extract_from_dex(dex_bytes)
}

fn dex_entry_order(name: &str) -> Option<u32> {
    if name == "classes.dex" {
        return Some(1);
    }
    let rest = name.strip_prefix("classes")?.strip_suffix(".dex")?;
    let number: u32 = rest.parse().ok()?;
    (number >= 2).then_some(number)
}

#[cfg(test)]
mod tests;
