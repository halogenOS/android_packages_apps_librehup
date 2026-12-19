// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use ring::signature::{Ed25519KeyPair, KeyPair};
use serde_json::{Value, json};

use super::{
    GearheadRelease, MetadataError, SIGNIFY_ED25519_ALGORITHM, SignifyKeyId,
    verify_and_parse_metadata_with_key,
};
use crate::test_support::TestError;
use crate::{GEARHEAD_PACKAGE, GEARHEAD_SIGNER_SHA256, MAX_APK_BYTES, MIN_METADATA_TIMESTAMP};

const KEY_ID: SignifyKeyId = *b"repokey1";
const OTHER_KEY_ID: SignifyKeyId = *b"otherkey";
const SIGNED_AT: u64 = MIN_METADATA_TIMESTAMP + 1_000;
const BASE_APK_HASH: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";
const BASE_APK_SHA256: [u8; 32] = [
    0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff,
    0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff,
];
const SPLIT_APK_HASH: &str = "ffeeddccbbaa99887766554433221100ffeeddccbbaa99887766554433221100";

struct RepositoryKey {
    key_pair: Ed25519KeyPair,
    key_id: SignifyKeyId,
}

impl RepositoryKey {
    fn new(key_id: SignifyKeyId) -> Result<Self, ring::error::KeyRejected> {
        let key_pair = Ed25519KeyPair::from_seed_unchecked(&[7; 32])?;
        Ok(Self { key_pair, key_id })
    }

    fn public_key_b64(&self) -> String {
        STANDARD.encode(
            [
                SIGNIFY_ED25519_ALGORITHM.as_slice(),
                &self.key_id,
                self.key_pair.public_key().as_ref(),
            ]
            .concat(),
        )
    }

    fn signature_line(&self, payload: &[u8]) -> String {
        STANDARD.encode(
            [
                SIGNIFY_ED25519_ALGORITHM.as_slice(),
                &self.key_id,
                self.key_pair.sign(payload).as_ref(),
            ]
            .concat(),
        )
    }

    fn sign(&self, payload: &[u8]) -> Vec<u8> {
        [
            payload,
            b"\n",
            self.signature_line(payload).as_bytes(),
            b"\n",
        ]
        .concat()
    }
}

fn variant(version_code: u64, channel: &str) -> Value {
    json!({
        "versionCode": version_code,
        "versionName": format!("{version_code}-{channel}"),
        "channel": channel,
        "minSdk": 32,
        "apks": ["split_config.arm64_v8a.apk", "base.apk"],
        "apkHashes": [SPLIT_APK_HASH, BASE_APK_HASH],
        "apkSizes": [1_000, 35_000_000],
        "apkGzSizes": [900, 18_000_000],
    })
}

fn metadata(time: u64, signatures: &[&str], variants: &[Value]) -> Vec<u8> {
    let variants: serde_json::Map<String, Value> = variants
        .iter()
        .map(|variant| (variant["versionCode"].to_string(), variant.clone()))
        .collect();
    let document = json!({
        "time": time,
        "packages": {
            "org.example.unrelated": { "description": "has no variants" },
            GEARHEAD_PACKAGE: {
                "signatures": signatures,
                "source": "Mirror",
                "variants": variants,
            },
        },
    });
    document.to_string().into_bytes()
}

fn stable_metadata() -> Vec<u8> {
    metadata(
        SIGNED_AT,
        &[GEARHEAD_SIGNER_SHA256],
        &[variant(179_664_044, "stable")],
    )
}

fn verify(raw: &[u8], key: &RepositoryKey) -> Result<GearheadRelease, MetadataError> {
    verify_and_parse_metadata_with_key(raw, &key.public_key_b64(), SIGNED_AT)
}

#[test]
fn signed_metadata_yields_the_base_apk_of_the_newest_stable_release() -> Result<(), TestError> {
    let key = RepositoryKey::new(KEY_ID)?;

    let release = verify(&key.sign(&stable_metadata()), &key)?;

    assert_eq!(
        release,
        GearheadRelease {
            metadata_time: SIGNED_AT,
            version_code: 179_664_044,
            version_name: "179664044-stable".to_owned(),
            base_apk_sha256: BASE_APK_SHA256,
            base_apk_size: 35_000_000,
            base_apk_gz_size: Some(18_000_000),
        }
    );
    Ok(())
}

#[test]
fn a_signature_line_ending_in_carriage_return_is_accepted() -> Result<(), TestError> {
    let key = RepositoryKey::new(KEY_ID)?;
    let payload = stable_metadata();
    let raw = [
        &payload,
        b"\n".as_slice(),
        key.signature_line(&payload).as_bytes(),
        b"\r\n",
    ]
    .concat();

    let release = verify(&raw, &key)?;

    assert_eq!(release.version_code(), 179_664_044);
    Ok(())
}

#[test]
fn a_changed_payload_fails_signature_verification() -> Result<(), TestError> {
    let key = RepositoryKey::new(KEY_ID)?;
    let payload = stable_metadata();
    let signature_line = key.signature_line(&payload);
    let tampered = String::from_utf8_lossy(&payload).replace("35000000", "35000001");
    let raw = format!("{tampered}\n{signature_line}\n");

    let result = verify(raw.as_bytes(), &key);

    assert!(matches!(result, Err(MetadataError::SignatureRejected(_))));
    Ok(())
}

#[test]
fn a_signature_from_another_key_id_is_rejected() -> Result<(), TestError> {
    let trusted = RepositoryKey::new(KEY_ID)?;
    let other = RepositoryKey::new(OTHER_KEY_ID)?;

    let result = verify(&other.sign(&stable_metadata()), &trusted);

    assert!(matches!(result, Err(MetadataError::KeyIdMismatch)));
    Ok(())
}

#[test]
fn a_second_signature_line_is_rejected() -> Result<(), TestError> {
    let key = RepositoryKey::new(KEY_ID)?;
    let payload = stable_metadata();
    let signature_line = key.signature_line(&payload);
    let raw = [
        payload.as_slice(),
        b"\n",
        signature_line.as_bytes(),
        b"\n",
        signature_line.as_bytes(),
        b"\n",
    ]
    .concat();

    let result = verify(&raw, &key);

    assert!(matches!(result, Err(MetadataError::ExtraSignatureLines)));
    Ok(())
}

#[test]
fn metadata_without_a_signature_line_is_rejected() -> Result<(), TestError> {
    let key = RepositoryKey::new(KEY_ID)?;

    for raw in [
        stable_metadata(),
        [stable_metadata(), b"\n\r\n".to_vec()].concat(),
    ] {
        let result = verify(&raw, &key);

        assert!(matches!(result, Err(MetadataError::MissingSignatureLine)));
    }
    Ok(())
}

#[test]
fn a_truncated_signature_is_rejected() -> Result<(), TestError> {
    let key = RepositoryKey::new(KEY_ID)?;
    let payload = stable_metadata();
    let short_signature = STANDARD.encode([SIGNIFY_ED25519_ALGORITHM.as_slice(), &KEY_ID].concat());
    let raw = [payload.as_slice(), b"\n", short_signature.as_bytes()].concat();

    let result = verify(&raw, &key);

    assert!(matches!(result, Err(MetadataError::MalformedSignature)));
    Ok(())
}

#[test]
fn metadata_older_than_the_last_verified_time_is_a_rollback() -> Result<(), TestError> {
    let key = RepositoryKey::new(KEY_ID)?;
    let raw = key.sign(&stable_metadata());

    let result = verify_and_parse_metadata_with_key(&raw, &key.public_key_b64(), SIGNED_AT + 1);

    assert!(matches!(
        result,
        Err(MetadataError::RolledBack {
            time: SIGNED_AT,
            minimum
        }) if minimum == SIGNED_AT + 1
    ));
    Ok(())
}

#[test]
fn metadata_older_than_the_built_in_minimum_is_a_rollback() -> Result<(), TestError> {
    let key = RepositoryKey::new(KEY_ID)?;
    let old = MIN_METADATA_TIMESTAMP - 1;
    let raw = key.sign(&metadata(
        old,
        &[GEARHEAD_SIGNER_SHA256],
        &[variant(1, "stable")],
    ));

    let result = verify_and_parse_metadata_with_key(&raw, &key.public_key_b64(), 0);

    assert!(matches!(
        result,
        Err(MetadataError::RolledBack { time, minimum: MIN_METADATA_TIMESTAMP }) if time == old
    ));
    Ok(())
}

#[test]
fn a_package_signed_by_another_signer_is_rejected() -> Result<(), TestError> {
    let key = RepositoryKey::new(KEY_ID)?;

    for signatures in [&[SPLIT_APK_HASH][..], &[]] {
        let raw = key.sign(&metadata(SIGNED_AT, signatures, &[variant(1, "stable")]));

        let result = verify(&raw, &key);

        assert!(matches!(result, Err(MetadataError::SignerMismatch)));
    }
    Ok(())
}

#[test]
fn the_signer_hash_is_compared_without_regard_to_case() -> Result<(), TestError> {
    let key = RepositoryKey::new(KEY_ID)?;
    let upper = GEARHEAD_SIGNER_SHA256.to_ascii_uppercase();
    let raw = key.sign(&metadata(SIGNED_AT, &[&upper], &[variant(1, "stable")]));

    let release = verify(&raw, &key)?;

    assert_eq!(release.version_code(), 1);
    Ok(())
}

#[test]
fn a_newer_beta_does_not_replace_the_newest_stable_release() -> Result<(), TestError> {
    let key = RepositoryKey::new(KEY_ID)?;
    let raw = key.sign(&metadata(
        SIGNED_AT,
        &[GEARHEAD_SIGNER_SHA256],
        &[
            variant(100, "stable"),
            variant(300, "beta"),
            variant(200, "stable"),
        ],
    ));

    let release = verify(&raw, &key)?;

    assert_eq!(release.version_code(), 200);
    assert_eq!(release.version_name(), "200-stable");
    Ok(())
}

#[test]
fn without_a_stable_release_the_newest_of_any_channel_is_chosen() -> Result<(), TestError> {
    let key = RepositoryKey::new(KEY_ID)?;
    let raw = key.sign(&metadata(
        SIGNED_AT,
        &[GEARHEAD_SIGNER_SHA256],
        &[
            variant(300, "beta"),
            variant(400, "nightly"),
            variant(200, "alpha"),
        ],
    ));

    let release = verify(&raw, &key)?;

    assert_eq!(release.version_code(), 400);
    Ok(())
}

#[test]
fn two_newest_variants_with_one_version_code_are_ambiguous() -> Result<(), TestError> {
    let key = RepositoryKey::new(KEY_ID)?;
    let mut duplicate = variant(200, "stable");
    duplicate["versionName"] = json!("duplicate");
    let variants: serde_json::Map<String, Value> = [
        ("200".to_owned(), variant(200, "stable")),
        ("200-duplicate".to_owned(), duplicate),
    ]
    .into_iter()
    .collect();
    let document = json!({
        "time": SIGNED_AT,
        "packages": {
            GEARHEAD_PACKAGE: { "signatures": [GEARHEAD_SIGNER_SHA256], "variants": variants },
        },
    });

    let result = verify(&key.sign(document.to_string().as_bytes()), &key);

    assert!(matches!(
        result,
        Err(MetadataError::AmbiguousVersionCode { version_code: 200 })
    ));
    Ok(())
}

#[test]
fn a_base_apk_size_outside_the_accepted_range_is_rejected() -> Result<(), TestError> {
    let key = RepositoryKey::new(KEY_ID)?;

    for size in [0, MAX_APK_BYTES + 1] {
        let mut oversized = variant(5, "stable");
        oversized["apkSizes"] = json!([1_000, size]);
        let raw = key.sign(&metadata(
            SIGNED_AT,
            &[GEARHEAD_SIGNER_SHA256],
            &[oversized],
        ));

        let result = verify(&raw, &key);

        assert!(matches!(
            result,
            Err(MetadataError::BaseApkSizeOutOfRange { version_code: 5, size: rejected })
                if rejected == size
        ));
    }
    Ok(())
}

#[test]
fn a_base_apk_hash_that_is_not_64_hex_digits_is_rejected() -> Result<(), TestError> {
    let key = RepositoryKey::new(KEY_ID)?;

    for hash in [
        &BASE_APK_HASH[2..],
        "zz112233445566778899aabbccddeeff00112233445566778899aabbccddeeff",
    ] {
        let mut malformed = variant(5, "stable");
        malformed["apkHashes"] = json!([SPLIT_APK_HASH, hash]);
        let raw = key.sign(&metadata(
            SIGNED_AT,
            &[GEARHEAD_SIGNER_SHA256],
            &[malformed],
        ));

        let result = verify(&raw, &key);

        assert!(matches!(
            result,
            Err(MetadataError::MalformedBaseApkHash { version_code: 5 })
        ));
    }
    Ok(())
}

#[test]
fn a_release_without_base_apk_is_rejected() -> Result<(), TestError> {
    let key = RepositoryKey::new(KEY_ID)?;
    let mut split_only = variant(5, "stable");
    split_only["apks"] = json!(["split_config.arm64_v8a.apk", "split_config.de.apk"]);
    let raw = key.sign(&metadata(
        SIGNED_AT,
        &[GEARHEAD_SIGNER_SHA256],
        &[split_only],
    ));

    let result = verify(&raw, &key);

    assert!(matches!(
        result,
        Err(MetadataError::MissingBaseApk { version_code: 5 })
    ));
    Ok(())
}

#[test]
fn the_download_urls_follow_the_repository_package_layout() {
    let release = GearheadRelease {
        metadata_time: SIGNED_AT,
        version_code: 179_664_044,
        version_name: "17.9.664044-release".to_owned(),
        base_apk_sha256: BASE_APK_SHA256,
        base_apk_size: 35_000_000,
        base_apk_gz_size: Some(18_000_000),
    };
    let uncompressed_only = GearheadRelease {
        base_apk_gz_size: None,
        ..release.clone()
    };

    assert_eq!(
        release.base_apk_url(),
        "https://apps.grapheneos.org/packages/com.google.android.projection.gearhead/179664044/base.apk"
    );
    assert_eq!(
        release.base_apk_gz_url().as_deref(),
        Some(
            "https://apps.grapheneos.org/packages/com.google.android.projection.gearhead/179664044/base.apk.gz"
        )
    );
    assert_eq!(uncompressed_only.base_apk_gz_url(), None);
}
