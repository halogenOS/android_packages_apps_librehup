// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use ring::signature::{ED25519, UnparsedPublicKey};
use serde::Deserialize;

use crate::{
    GEARHEAD_PACKAGE, GEARHEAD_SIGNER_SHA256, MAX_APK_BYTES, MAX_METADATA_BYTES,
    MIN_METADATA_TIMESTAMP, REPO_BASE_URL, SIGNIFY_PUBLIC_KEY_B64,
};

const SIGNIFY_ALGORITHM_BYTES: usize = 2;
const SIGNIFY_ED25519_ALGORITHM: [u8; SIGNIFY_ALGORITHM_BYTES] = *b"Ed";
const SIGNIFY_KEY_ID_BYTES: usize = 8;
const ED25519_PUBLIC_KEY_BYTES: usize = 32;
const ED25519_SIGNATURE_BYTES: usize = 64;
const SHA256_BYTES: usize = 32;
const BASE_APK_NAME: &str = "base.apk";
const GZIP_SUFFIX: &str = ".gz";

type SignifyKeyId = [u8; SIGNIFY_KEY_ID_BYTES];

#[derive(Debug)]
pub enum MetadataError {
    TooLarge { length: usize },
    MissingSignatureLine,
    ExtraSignatureLines,
    PublicKeyBase64(base64::DecodeError),
    MalformedPublicKey,
    SignatureBase64(base64::DecodeError),
    MalformedSignature,
    KeyIdMismatch,
    SignatureRejected(ring::error::Unspecified),
    Json(serde_json::Error),
    RolledBack { time: u64, minimum: u64 },
    MissingPackage,
    PackageJson(serde_json::Error),
    SignerMismatch,
    NoVariants,
    AmbiguousVersionCode { version_code: u64 },
    MissingBaseApk { version_code: u64 },
    MissingBaseApkHash { version_code: u64 },
    MalformedBaseApkHash { version_code: u64 },
    MissingBaseApkSize { version_code: u64 },
    BaseApkSizeOutOfRange { version_code: u64, size: u64 },
    BaseApkGzSizeOutOfRange { version_code: u64, size: u64 },
}

impl Display for MetadataError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooLarge { length } => write!(
                formatter,
                "the {length}-byte repository metadata exceeds the {MAX_METADATA_BYTES}-byte limit"
            ),
            Self::MissingSignatureLine => {
                formatter.write_str("the repository metadata has no signature line")
            }
            Self::ExtraSignatureLines => {
                formatter.write_str("the repository metadata has more than one signature line")
            }
            Self::PublicKeyBase64(_) => {
                formatter.write_str("cannot decode the repository public key as base64")
            }
            Self::MalformedPublicKey => {
                formatter.write_str("the repository public key is not a signify Ed25519 key")
            }
            Self::SignatureBase64(_) => {
                formatter.write_str("cannot decode the metadata signature as base64")
            }
            Self::MalformedSignature => {
                formatter.write_str("the metadata signature is not a signify Ed25519 signature")
            }
            Self::KeyIdMismatch => {
                formatter.write_str("the metadata was signed by a different repository key")
            }
            Self::SignatureRejected(_) => {
                formatter.write_str("the metadata signature does not match its contents")
            }
            Self::Json(_) => formatter.write_str("cannot parse the repository metadata"),
            Self::RolledBack { time, minimum } => write!(
                formatter,
                "the repository metadata from {time} is older than the accepted minimum {minimum}"
            ),
            Self::MissingPackage => write!(
                formatter,
                "the repository metadata does not list {GEARHEAD_PACKAGE}"
            ),
            Self::PackageJson(_) => write!(
                formatter,
                "cannot parse the repository entry for {GEARHEAD_PACKAGE}"
            ),
            Self::SignerMismatch => write!(
                formatter,
                "the repository entry for {GEARHEAD_PACKAGE} is not signed by the expected signer"
            ),
            Self::NoVariants => write!(
                formatter,
                "the repository entry for {GEARHEAD_PACKAGE} has no variants"
            ),
            Self::AmbiguousVersionCode { version_code } => write!(
                formatter,
                "several variants of {GEARHEAD_PACKAGE} share the version code {version_code}"
            ),
            Self::MissingBaseApk { version_code } => write!(
                formatter,
                "version {version_code} of {GEARHEAD_PACKAGE} lists no {BASE_APK_NAME}"
            ),
            Self::MissingBaseApkHash { version_code } => write!(
                formatter,
                "version {version_code} of {GEARHEAD_PACKAGE} lists no hash for {BASE_APK_NAME}"
            ),
            Self::MalformedBaseApkHash { version_code } => write!(
                formatter,
                "version {version_code} of {GEARHEAD_PACKAGE} lists a malformed SHA-256 for \
                 {BASE_APK_NAME}"
            ),
            Self::MissingBaseApkSize { version_code } => write!(
                formatter,
                "version {version_code} of {GEARHEAD_PACKAGE} lists no size for {BASE_APK_NAME}"
            ),
            Self::BaseApkSizeOutOfRange { version_code, size } => write!(
                formatter,
                "version {version_code} of {GEARHEAD_PACKAGE} lists {BASE_APK_NAME} with \
                 {size} bytes, outside 1 to {MAX_APK_BYTES}"
            ),
            Self::BaseApkGzSizeOutOfRange { version_code, size } => write!(
                formatter,
                "version {version_code} of {GEARHEAD_PACKAGE} lists the compressed \
                 {BASE_APK_NAME} with {size} bytes, outside 1 to {MAX_APK_BYTES}"
            ),
        }
    }
}

impl StdError for MetadataError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::PublicKeyBase64(error) | Self::SignatureBase64(error) => Some(error),
            Self::SignatureRejected(error) => Some(error),
            Self::Json(error) | Self::PackageJson(error) => Some(error),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GearheadRelease {
    pub(crate) metadata_time: u64,
    pub(crate) version_code: u64,
    pub(crate) version_name: String,
    pub(crate) base_apk_sha256: [u8; SHA256_BYTES],
    pub(crate) base_apk_size: u64,
    pub(crate) base_apk_gz_size: Option<u64>,
}

impl GearheadRelease {
    #[must_use]
    pub const fn metadata_time(&self) -> u64 {
        self.metadata_time
    }

    #[must_use]
    pub const fn version_code(&self) -> u64 {
        self.version_code
    }

    #[must_use]
    pub fn version_name(&self) -> &str {
        &self.version_name
    }

    #[must_use]
    pub const fn base_apk_sha256(&self) -> &[u8; SHA256_BYTES] {
        &self.base_apk_sha256
    }

    #[must_use]
    pub const fn base_apk_size(&self) -> u64 {
        self.base_apk_size
    }

    #[must_use]
    pub const fn base_apk_gz_size(&self) -> Option<u64> {
        self.base_apk_gz_size
    }

    #[must_use]
    pub fn base_apk_url(&self) -> String {
        format!(
            "{REPO_BASE_URL}/packages/{GEARHEAD_PACKAGE}/{}/{BASE_APK_NAME}",
            self.version_code
        )
    }

    #[must_use]
    pub fn base_apk_gz_url(&self) -> Option<String> {
        self.base_apk_gz_size
            .map(|_| format!("{}{GZIP_SUFFIX}", self.base_apk_url()))
    }
}

/// # Errors
/// Rejects metadata with a missing or invalid signature, metadata older than `min_timestamp` or
/// the built-in minimum, and package entries without a usable base APK.
pub fn verify_and_parse_metadata(
    raw: &[u8],
    min_timestamp: u64,
) -> Result<GearheadRelease, MetadataError> {
    verify_and_parse_metadata_with_key(raw, SIGNIFY_PUBLIC_KEY_B64, min_timestamp)
}

/// # Errors
/// See [`verify_and_parse_metadata`].
fn verify_and_parse_metadata_with_key(
    raw: &[u8],
    public_key_b64: &str,
    min_timestamp: u64,
) -> Result<GearheadRelease, MetadataError> {
    if raw.len() > MAX_METADATA_BYTES {
        return Err(MetadataError::TooLarge { length: raw.len() });
    }
    let payload = verify_signed_payload(raw, public_key_b64)?;
    let mut metadata: Metadata = serde_json::from_slice(payload).map_err(MetadataError::Json)?;
    let minimum = MIN_METADATA_TIMESTAMP.max(min_timestamp);
    if metadata.time < minimum {
        return Err(MetadataError::RolledBack {
            time: metadata.time,
            minimum,
        });
    }
    let package = metadata
        .packages
        .remove(GEARHEAD_PACKAGE)
        .ok_or(MetadataError::MissingPackage)?;
    let package: Package = serde_json::from_value(package).map_err(MetadataError::PackageJson)?;
    if !package
        .signatures
        .iter()
        .any(|signer| signer.eq_ignore_ascii_case(GEARHEAD_SIGNER_SHA256))
    {
        return Err(MetadataError::SignerMismatch);
    }
    let variant = select_variant(package.variants)?;
    read_release(metadata.time, variant)
}

fn verify_signed_payload<'raw>(
    raw: &'raw [u8],
    public_key_b64: &str,
) -> Result<&'raw [u8], MetadataError> {
    let mut lines = raw.splitn(2, |byte| *byte == b'\n');
    let payload = lines.next().unwrap_or(raw);
    let signature_line =
        trim_line_endings(lines.next().ok_or(MetadataError::MissingSignatureLine)?);
    if signature_line.is_empty() {
        return Err(MetadataError::MissingSignatureLine);
    }
    if signature_line.contains(&b'\n') {
        return Err(MetadataError::ExtraSignatureLines);
    }
    let decoded_key = STANDARD
        .decode(public_key_b64)
        .map_err(MetadataError::PublicKeyBase64)?;
    let (key_id, public_key) = split_signify_record::<ED25519_PUBLIC_KEY_BYTES>(&decoded_key)
        .ok_or(MetadataError::MalformedPublicKey)?;
    let decoded_signature = STANDARD
        .decode(signature_line)
        .map_err(MetadataError::SignatureBase64)?;
    let (signature_key_id, signature) =
        split_signify_record::<ED25519_SIGNATURE_BYTES>(&decoded_signature)
            .ok_or(MetadataError::MalformedSignature)?;
    if signature_key_id != key_id {
        return Err(MetadataError::KeyIdMismatch);
    }
    UnparsedPublicKey::new(&ED25519, public_key)
        .verify(payload, &signature)
        .map_err(MetadataError::SignatureRejected)?;
    Ok(payload)
}

fn trim_line_endings(mut text: &[u8]) -> &[u8] {
    while let [rest @ .., b'\r' | b'\n'] = text {
        text = rest;
    }
    text
}

fn split_signify_record<const BYTES: usize>(record: &[u8]) -> Option<(SignifyKeyId, [u8; BYTES])> {
    let (algorithm, rest) = record.split_first_chunk::<SIGNIFY_ALGORITHM_BYTES>()?;
    let (key_id, value) = rest.split_first_chunk::<SIGNIFY_KEY_ID_BYTES>()?;
    let value = <[u8; BYTES]>::try_from(value).ok()?;
    (*algorithm == SIGNIFY_ED25519_ALGORITHM).then_some((*key_id, value))
}

fn select_variant(variants: BTreeMap<String, Variant>) -> Result<Variant, MetadataError> {
    let (stable, other): (Vec<Variant>, Vec<Variant>) = variants
        .into_values()
        .partition(|variant| variant.channel == Some(ReleaseChannel::Stable));
    let mut candidates = if stable.is_empty() { other } else { stable };
    candidates.sort_unstable_by_key(|variant| Reverse(variant.version_code));
    let mut newest_first = candidates.into_iter();
    let newest = newest_first.next().ok_or(MetadataError::NoVariants)?;
    if newest_first
        .next()
        .is_some_and(|runner_up| runner_up.version_code == newest.version_code)
    {
        return Err(MetadataError::AmbiguousVersionCode {
            version_code: newest.version_code,
        });
    }
    Ok(newest)
}

fn read_release(metadata_time: u64, variant: Variant) -> Result<GearheadRelease, MetadataError> {
    let version_code = variant.version_code;
    let index = variant
        .apks
        .iter()
        .position(|name| name == BASE_APK_NAME)
        .ok_or(MetadataError::MissingBaseApk { version_code })?;
    let hash = variant
        .apk_hashes
        .get(index)
        .ok_or(MetadataError::MissingBaseApkHash { version_code })?;
    let base_apk_sha256 =
        decode_sha256_hex(hash).ok_or(MetadataError::MalformedBaseApkHash { version_code })?;
    let base_apk_size = *variant
        .apk_sizes
        .get(index)
        .ok_or(MetadataError::MissingBaseApkSize { version_code })?;
    if !is_accepted_apk_size(base_apk_size) {
        return Err(MetadataError::BaseApkSizeOutOfRange {
            version_code,
            size: base_apk_size,
        });
    }
    let base_apk_gz_size = variant
        .apk_gz_sizes
        .and_then(|sizes| sizes.get(index).copied());
    if let Some(size) = base_apk_gz_size.filter(|size| !is_accepted_apk_size(*size)) {
        return Err(MetadataError::BaseApkGzSizeOutOfRange { version_code, size });
    }
    Ok(GearheadRelease {
        metadata_time,
        version_code,
        version_name: variant.version_name,
        base_apk_sha256,
        base_apk_size,
        base_apk_gz_size,
    })
}

fn is_accepted_apk_size(size: u64) -> bool {
    (1..=MAX_APK_BYTES).contains(&size)
}

fn decode_sha256_hex(text: &str) -> Option<[u8; SHA256_BYTES]> {
    let (pairs, remainder) = text.as_bytes().as_chunks::<2>();
    if !remainder.is_empty() {
        return None;
    }
    let bytes = pairs
        .iter()
        .map(|[high, low]| Some((hex_digit(*high)? << 4) | hex_digit(*low)?))
        .collect::<Option<Vec<u8>>>()?;
    <[u8; SHA256_BYTES]>::try_from(bytes).ok()
}

fn hex_digit(character: u8) -> Option<u8> {
    char::from(character)
        .to_digit(16)
        .and_then(|digit| u8::try_from(digit).ok())
}

#[derive(Deserialize)]
struct Metadata {
    time: u64,
    packages: BTreeMap<String, serde_json::Value>,
}

#[derive(Deserialize)]
struct Package {
    signatures: Vec<String>,
    variants: BTreeMap<String, Variant>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Variant {
    version_code: u64,
    version_name: String,
    channel: Option<ReleaseChannel>,
    apks: Vec<String>,
    apk_hashes: Vec<String>,
    apk_sizes: Vec<u64>,
    apk_gz_sizes: Option<Vec<u64>>,
}

#[derive(Debug, PartialEq, Eq)]
enum ReleaseChannel {
    Stable,
    Beta,
    Alpha,
    Unknown,
}

impl<'de> Deserialize<'de> for ReleaseChannel {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let spelling = String::deserialize(deserializer)?;
        Ok(match spelling.as_str() {
            "stable" => Self::Stable,
            "beta" => Self::Beta,
            "alpha" => Self::Alpha,
            _ => Self::Unknown,
        })
    }
}

#[cfg(test)]
mod tests;
