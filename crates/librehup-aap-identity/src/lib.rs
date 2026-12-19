// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

mod aes256;
pub mod extract;
mod failure;
pub mod metadata;
pub mod store;
mod tls_identity;
pub mod zip;

#[cfg(test)]
mod test_support;

pub use extract::{
    CertificateParseError, ExtractError, ExtractedIdentity, VerifyError,
    certificate_not_after_unix, extract_from_apk_file, extract_from_dex, verify_file_sha256,
};
pub use failure::CertificateFailure;
pub use metadata::{GearheadRelease, MetadataError, verify_and_parse_metadata};
pub use store::{
    Consent, IdentityOrigin, IdentityStore, LoadedIdentity, StoreError, StoredState,
    should_check_for_update, should_download_release,
};

pub const REPO_BASE_URL: &str = "https://apps.grapheneos.org";
pub const METADATA_URL: &str = "https://apps.grapheneos.org/metadata.1.0.sjson";
pub const SIGNIFY_PUBLIC_KEY_B64: &str = "RWQtZwEu1br1lMh911L3yPOs97cQb9LOks/ALBbqGl21ul695ocWR/ir";
pub const GEARHEAD_PACKAGE: &str = "com.google.android.projection.gearhead";
pub const GEARHEAD_SIGNER_SHA256: &str =
    "1ca8dcc0bed3cbd872d2cb791200c0292ca9975768a82d676b8b424fb65b5295";
pub const MIN_METADATA_TIMESTAMP: u64 = 1_790_000_000;
pub const UPDATE_CHECK_INTERVAL_SECS: u64 = 86_400;
pub const EXPIRY_RENEWAL_LEAD_SECS: u64 = 14 * 86_400;
pub const MAX_METADATA_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_APK_BYTES: u64 = 128 * 1024 * 1024;
