// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::fs::{self, Permissions};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use super::{
    CERTIFICATE_FILE, Consent, IdentityStore, PRIVATE_KEY_FILE, STATE_FILE, StoreError,
    StoredState, should_check_for_update, should_download_release,
};
use crate::extract::ExtractedIdentity;
use crate::metadata::GearheadRelease;
use crate::store::IdentityOrigin;
use crate::test_support::{ScratchDirectory, TestError, generate_test_identity};
use crate::{EXPIRY_RENEWAL_LEAD_SECS, UPDATE_CHECK_INTERVAL_SECS};

const NOT_AFTER_UNIX: u64 = 2_000_000_000;
const NOW_UNIX: u64 = 1_800_000_000;
const PERMISSION_BITS: u32 = 0o777;

fn extracted_identity(not_after_unix: u64) -> Result<ExtractedIdentity, TestError> {
    let generated = generate_test_identity(not_after_unix)?;
    Ok(ExtractedIdentity::new(
        generated.certificate_der,
        generated.private_key_pkcs8_der,
    )?)
}

fn mode(path: &Path) -> Result<u32, TestError> {
    Ok(fs::metadata(path)?.permissions().mode() & PERMISSION_BITS)
}

fn directory_listing(path: &Path) -> Result<Vec<String>, TestError> {
    let mut names = fs::read_dir(path)?
        .map(|entry| Ok(entry?.file_name().to_string_lossy().into_owned()))
        .collect::<Result<Vec<_>, TestError>>()?;
    names.sort_unstable();
    Ok(names)
}

#[test]
fn a_saved_identity_loads_back_from_owner_only_files() -> Result<(), TestError> {
    let scratch = ScratchDirectory::new("store-round-trip")?;
    let directory = scratch.path().join("files").join("aap-identity");
    let store = IdentityStore::new(directory.clone())?;
    let extracted = extracted_identity(NOT_AFTER_UNIX)?;

    assert!(!store.has_identity_files());
    store.save_identity(&extracted)?;
    let loaded = store.load_identity()?;

    assert!(store.has_identity_files());
    assert_eq!(
        loaded.map(|identity| identity.not_after_unix),
        Some(NOT_AFTER_UNIX)
    );
    assert_eq!(
        fs::read(directory.join(CERTIFICATE_FILE))?,
        extracted.certificate_der()
    );
    assert_eq!(
        fs::read(directory.join(PRIVATE_KEY_FILE))?,
        extracted.private_key_pkcs8_der()
    );
    assert_eq!(mode(&directory)?, 0o700);
    assert_eq!(mode(&directory.join(CERTIFICATE_FILE))?, 0o600);
    assert_eq!(mode(&directory.join(PRIVATE_KEY_FILE))?, 0o600);
    assert_eq!(
        directory_listing(&directory)?,
        [CERTIFICATE_FILE, PRIVATE_KEY_FILE]
    );
    Ok(())
}

#[test]
fn an_existing_directory_is_made_owner_only() -> Result<(), TestError> {
    let scratch = ScratchDirectory::new("store-existing-directory")?;
    let directory = scratch.path().join("aap-identity");
    fs::create_dir(&directory)?;
    fs::set_permissions(&directory, Permissions::from_mode(0o755))?;

    let store = IdentityStore::new(directory.clone())?;

    assert!(!store.has_identity_files());
    assert_eq!(mode(&directory)?, 0o700);
    Ok(())
}

#[test]
fn a_new_identity_replaces_the_previous_one() -> Result<(), TestError> {
    let scratch = ScratchDirectory::new("store-replace")?;
    let store = IdentityStore::new(scratch.path().to_path_buf())?;
    store.save_identity(&extracted_identity(NOT_AFTER_UNIX)?)?;

    store.save_identity(&extracted_identity(NOT_AFTER_UNIX + 1)?)?;

    assert_eq!(
        store
            .load_identity()?
            .map(|identity| identity.not_after_unix),
        Some(NOT_AFTER_UNIX + 1)
    );
    Ok(())
}

#[test]
fn a_save_that_cannot_write_both_files_keeps_the_previous_pair() -> Result<(), TestError> {
    let scratch = ScratchDirectory::new("store-failed-save")?;
    let store = IdentityStore::new(scratch.path().to_path_buf())?;
    let previous = extracted_identity(NOT_AFTER_UNIX)?;
    store.save_identity(&previous)?;
    let blocked_temporary = scratch.path().join("private-key.der.new");
    fs::create_dir(&blocked_temporary)?;

    let result = store.save_identity(&extracted_identity(NOT_AFTER_UNIX + 1)?);

    assert!(matches!(
        result,
        Err(StoreError::RemoveStaleTemporaryFile(_))
    ));
    assert_eq!(
        fs::read(scratch.path().join(CERTIFICATE_FILE))?,
        previous.certificate_der()
    );
    assert_eq!(
        fs::read(scratch.path().join(PRIVATE_KEY_FILE))?,
        previous.private_key_pkcs8_der()
    );
    assert!(!scratch.path().join("certificate.der.new").exists());
    assert_eq!(
        store
            .load_identity()?
            .map(|identity| identity.not_after_unix),
        Some(NOT_AFTER_UNIX)
    );
    Ok(())
}

#[test]
fn nothing_stored_loads_as_none() -> Result<(), TestError> {
    let scratch = ScratchDirectory::new("store-empty")?;
    let store = IdentityStore::new(scratch.path().to_path_buf())?;

    assert!(store.load_identity()?.is_none());
    Ok(())
}

#[test]
fn a_certificate_or_key_without_its_partner_is_an_incomplete_pair() -> Result<(), TestError> {
    let extracted = extracted_identity(NOT_AFTER_UNIX)?;

    for (present, bytes) in [
        (CERTIFICATE_FILE, extracted.certificate_der()),
        (PRIVATE_KEY_FILE, extracted.private_key_pkcs8_der()),
    ] {
        let scratch = ScratchDirectory::new(&format!("store-incomplete-{present}"))?;
        let store = IdentityStore::new(scratch.path().to_path_buf())?;
        fs::write(scratch.path().join(present), bytes)?;

        assert!(matches!(
            store.load_identity(),
            Err(StoreError::IncompletePair)
        ));
        assert!(!store.has_identity_files());
    }
    Ok(())
}

#[test]
fn a_stored_key_for_another_certificate_is_rejected() -> Result<(), TestError> {
    let scratch = ScratchDirectory::new("store-mismatched")?;
    let store = IdentityStore::new(scratch.path().to_path_buf())?;
    store.save_identity(&extracted_identity(NOT_AFTER_UNIX)?)?;
    let other = generate_test_identity(NOT_AFTER_UNIX)?;
    fs::write(
        scratch.path().join(PRIVATE_KEY_FILE),
        other.private_key_pkcs8_der.as_slice(),
    )?;

    assert!(matches!(
        store.load_identity(),
        Err(StoreError::InvalidIdentity(_))
    ));
    Ok(())
}

#[test]
fn removing_the_identity_deletes_both_files_and_leftover_copies() -> Result<(), TestError> {
    let scratch = ScratchDirectory::new("store-remove")?;
    let store = IdentityStore::new(scratch.path().to_path_buf())?;
    store.save_identity(&extracted_identity(NOT_AFTER_UNIX)?)?;
    store.save_state(&StoredState::default())?;
    fs::write(
        scratch.path().join("private-key.der.new"),
        b"interrupted save",
    )?;

    store.remove_identity()?;
    store.remove_identity()?;

    assert!(!store.has_identity_files());
    assert!(store.load_identity()?.is_none());
    assert_eq!(directory_listing(scratch.path())?, [STATE_FILE]);
    Ok(())
}

#[test]
fn without_a_state_file_nothing_is_decided() -> Result<(), TestError> {
    let scratch = ScratchDirectory::new("store-state-default")?;
    let store = IdentityStore::new(scratch.path().to_path_buf())?;

    assert_eq!(store.read_state()?, StoredState::default());
    assert_eq!(store.read_state()?.consent, Consent::Undecided);
    Ok(())
}

#[test]
fn a_saved_state_reads_back_from_an_owner_only_file() -> Result<(), TestError> {
    let scratch = ScratchDirectory::new("store-state")?;
    let store = IdentityStore::new(scratch.path().to_path_buf())?;
    let state = StoredState {
        consent: Consent::Allowed,
        last_verified_metadata_time: Some(1_796_234_014),
        last_checked_unix: Some(NOW_UNIX),
        extracted_version_code: Some(179_664_044),
        extracted_version_name: Some("17.9.664044-release".to_owned()),
        extracted_origin: Some(IdentityOrigin::GrapheneOsRepo),
        certificate_not_after_unix: Some(NOT_AFTER_UNIX),
        certificate_removed: true,
    };

    store.save_state(&state)?;

    assert_eq!(store.read_state()?, state);
    assert_eq!(mode(&scratch.path().join(STATE_FILE))?, 0o600);
    assert_eq!(directory_listing(scratch.path())?, [STATE_FILE]);
    Ok(())
}

#[test]
fn a_malformed_state_file_is_reported() -> Result<(), TestError> {
    let scratch = ScratchDirectory::new("store-state-malformed")?;
    let store = IdentityStore::new(scratch.path().to_path_buf())?;
    fs::write(scratch.path().join(STATE_FILE), "consent = \"maybe\"\n")?;

    assert!(matches!(store.read_state(), Err(StoreError::ParseState(_))));
    Ok(())
}

fn release(version_code: u64) -> GearheadRelease {
    GearheadRelease {
        metadata_time: NOW_UNIX,
        version_code,
        version_name: version_code.to_string(),
        base_apk_sha256: [0; 32],
        base_apk_size: 1,
        base_apk_gz_size: None,
    }
}

fn healthy_state(consent: Consent) -> StoredState {
    StoredState {
        consent,
        last_verified_metadata_time: Some(NOW_UNIX - 10),
        last_checked_unix: Some(NOW_UNIX - 10),
        extracted_version_code: Some(100),
        extracted_version_name: Some("100".to_owned()),
        extracted_origin: Some(IdentityOrigin::GrapheneOsRepo),
        certificate_not_after_unix: Some(NOW_UNIX + EXPIRY_RENEWAL_LEAD_SECS + 1),
        certificate_removed: false,
    }
}

fn expiring_state(consent: Consent) -> StoredState {
    StoredState {
        certificate_not_after_unix: Some(NOW_UNIX + EXPIRY_RENEWAL_LEAD_SECS),
        last_checked_unix: Some(NOW_UNIX - UPDATE_CHECK_INTERVAL_SECS),
        ..healthy_state(consent)
    }
}

#[test]
fn without_consent_nothing_is_checked_or_downloaded() {
    for consent in [Consent::Undecided, Consent::Declined] {
        for state in [
            StoredState {
                consent,
                ..StoredState::default()
            },
            healthy_state(consent),
            expiring_state(consent),
        ] {
            for has_files in [false, true] {
                for tls_rejected in [false, true] {
                    assert!(!should_check_for_update(
                        &state,
                        has_files,
                        NOW_UNIX,
                        tls_rejected
                    ));
                    assert!(!should_download_release(
                        &state,
                        has_files,
                        &release(u64::MAX),
                        NOW_UNIX,
                        tls_rejected
                    ));
                }
            }
        }
    }
}

#[test]
fn with_consent_a_missing_identity_is_checked_and_downloaded_right_away() {
    let state = healthy_state(Consent::Allowed);

    assert!(should_check_for_update(&state, false, NOW_UNIX, false));
    assert!(should_download_release(
        &state,
        false,
        &release(100),
        NOW_UNIX,
        false
    ));
}

#[test]
fn a_healthy_identity_is_checked_periodically_and_updated_only_on_newer_version() {
    let recent = healthy_state(Consent::Allowed);
    let due = StoredState {
        last_checked_unix: Some(NOW_UNIX - UPDATE_CHECK_INTERVAL_SECS),
        ..healthy_state(Consent::Allowed)
    };

    assert!(!should_check_for_update(&recent, true, NOW_UNIX, false));
    assert!(should_check_for_update(&due, true, NOW_UNIX, false));
    assert!(should_download_release(
        &due,
        true,
        &release(101),
        NOW_UNIX,
        false
    ));
    assert!(!should_download_release(
        &due,
        true,
        &release(100),
        NOW_UNIX,
        false
    ));
}

#[test]
fn a_rejected_identity_is_checked_and_replaced_only_by_a_newer_release() {
    let state = healthy_state(Consent::Allowed);

    assert!(should_check_for_update(&state, true, NOW_UNIX, true));
    assert!(should_download_release(
        &state,
        true,
        &release(101),
        NOW_UNIX,
        true
    ));
    assert!(!should_download_release(
        &state,
        true,
        &release(100),
        NOW_UNIX,
        true
    ));
}

#[test]
fn an_expiring_identity_is_checked_once_per_interval_and_replaced_by_a_newer_release() {
    let due = expiring_state(Consent::Allowed);
    let checked_recently = StoredState {
        last_checked_unix: Some(NOW_UNIX - UPDATE_CHECK_INTERVAL_SECS + 1),
        ..expiring_state(Consent::Allowed)
    };

    assert!(should_check_for_update(&due, true, NOW_UNIX, false));
    assert!(!should_check_for_update(
        &checked_recently,
        true,
        NOW_UNIX,
        false
    ));
    assert!(should_download_release(
        &due,
        true,
        &release(101),
        NOW_UNIX,
        false
    ));
    assert!(!should_download_release(
        &due,
        true,
        &release(100),
        NOW_UNIX,
        false
    ));
}

#[test]
fn a_last_check_in_the_future_counts_as_due() {
    let state = StoredState {
        last_checked_unix: Some(NOW_UNIX + 1),
        ..expiring_state(Consent::Allowed)
    };

    assert!(should_check_for_update(&state, true, NOW_UNIX, false));
}

#[test]
fn a_removed_certificate_is_not_automatically_checked_again() {
    let state = StoredState {
        consent: Consent::Allowed,
        certificate_removed: true,
        ..StoredState::default()
    };

    for tls_rejected in [false, true] {
        assert!(!should_check_for_update(
            &state,
            false,
            NOW_UNIX,
            tls_rejected
        ));
    }
}

#[test]
fn a_state_file_without_certificate_removed_defaults_it_to_false() -> Result<(), TestError> {
    let scratch = ScratchDirectory::new("store-state-compat")?;
    let store = IdentityStore::new(scratch.path().to_path_buf())?;
    fs::write(scratch.path().join(STATE_FILE), "consent = \"allowed\"\n")?;

    let state = store.read_state()?;
    assert_eq!(state.consent, Consent::Allowed);
    assert!(!state.certificate_removed);
    Ok(())
}
