// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::cell::RefCell;
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use librehup_aap_identity::{
    CertificateFailure, Consent, ExtractError, IdentityStore, StoreError, StoredState, VerifyError,
};

use super::{
    CertificateSource, Compression, DownloadLimits, GuardedStore, IdentityPresence, InstalledError,
    InstalledOutcome, RepositoryOutcome, SharedIdentityStore, SourceError, TransferFailure,
    UpdateError, UpdateReport, UpdateRequest, run_update,
};
use crate::private_file::tests::scratch_directory;
use crate::vehicle_certificate::{CheckReason, UpdateRuns, VehicleCertificateStatus};

const NOW: u64 = 1_800_000_000;
const CERTIFICATE_DER: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../librehup-aap-protocol/tests/fixtures/test-identity-certificate.der"
));
const PRIVATE_KEY_DER: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../librehup-aap-protocol/tests/fixtures/test-identity-key.der"
));

#[derive(Clone, Debug, PartialEq, Eq)]
enum Call {
    InstalledPackage,
    FetchMetadata,
    Download {
        url: String,
        compression: Compression,
        limits: DownloadLimits,
    },
    CheckSigner(PathBuf),
}

#[derive(Debug, PartialEq, Eq)]
struct TransferRefused(TransferFailure);

impl Display for TransferRefused {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "the test repository refused the transfer: {}",
            self.0
        )
    }
}

impl StdError for TransferRefused {}

impl SourceError for TransferRefused {
    fn transfer_failure(&self) -> Option<TransferFailure> {
        Some(self.0)
    }
}

enum Metadata {
    Fails(TransferFailure),
    Answers(Vec<u8>),
}

struct FakeSource {
    calls: RefCell<Vec<Call>>,
    installed: Option<PathBuf>,
    metadata: Metadata,
    revoke_while_fetching: Option<SharedIdentityStore>,
}

impl FakeSource {
    fn new(metadata: Metadata) -> Self {
        Self {
            calls: RefCell::default(),
            installed: None,
            metadata,
            revoke_while_fetching: None,
        }
    }

    fn calls(&self) -> Vec<Call> {
        self.calls.borrow().clone()
    }
}

impl CertificateSource for FakeSource {
    type Error = TransferRefused;
    type Download = PathBuf;

    fn installed_package(&self) -> Result<Option<PathBuf>, Self::Error> {
        self.calls.borrow_mut().push(Call::InstalledPackage);
        Ok(self.installed.clone())
    }

    fn fetch_metadata(&self) -> Result<Vec<u8>, Self::Error> {
        self.calls.borrow_mut().push(Call::FetchMetadata);
        if let Some(store) = &self.revoke_while_fetching {
            store
                .with(super::GuardedStore::decline)
                .unwrap_or_else(|error| panic!("cannot decline in the test: {error}"));
        }
        match &self.metadata {
            Metadata::Fails(failure) => Err(TransferRefused(*failure)),
            Metadata::Answers(raw) => Ok(raw.clone()),
        }
    }

    fn download(
        &self,
        url: &str,
        compression: Compression,
        limits: DownloadLimits,
    ) -> Result<Self::Download, Self::Error> {
        self.calls.borrow_mut().push(Call::Download {
            url: url.to_owned(),
            compression,
            limits,
        });
        Err(TransferRefused(TransferFailure::Unreachable))
    }

    fn is_signed_by_projection_signer(&self, apk: &Path) -> Result<bool, Self::Error> {
        self.calls
            .borrow_mut()
            .push(Call::CheckSigner(apk.to_owned()));
        Ok(false)
    }
}

fn store_with(test: &str, state: &StoredState) -> (SharedIdentityStore, IdentityStore) {
    let directory = scratch_directory(test).join("aap-identity");
    let open = || {
        IdentityStore::new(directory.clone())
            .unwrap_or_else(|error| panic!("cannot open the test store: {error}"))
    };
    open()
        .save_state(state)
        .unwrap_or_else(|error| panic!("cannot save the test state: {error}"));
    (SharedIdentityStore::new(open()), open())
}

fn store_holding_identity(test: &str, state_text: &str) -> (SharedIdentityStore, IdentityStore) {
    let directory = scratch_directory(test).join("aap-identity");
    let open = || {
        IdentityStore::new(directory.clone())
            .unwrap_or_else(|error| panic!("cannot open the test store: {error}"))
    };
    let files = open();
    for (name, bytes) in [
        ("certificate.der", CERTIFICATE_DER),
        ("private-key.der", PRIVATE_KEY_DER),
        ("state.toml", state_text.as_bytes()),
    ] {
        fs::write(directory.join(name), bytes)
            .unwrap_or_else(|error| panic!("cannot write the test {name}: {error}"));
    }
    (SharedIdentityStore::new(open()), files)
}

fn consented(consent: Consent) -> StoredState {
    StoredState {
        consent,
        ..StoredState::default()
    }
}

fn request(
    store: &SharedIdentityStore,
    reason: CheckReason,
    rejected_by_vehicle: bool,
) -> UpdateRequest {
    UpdateRequest {
        generation: store.with(|guarded| guarded.generation()),
        reason,
        rejected_by_vehicle,
        now_unix: NOW,
    }
}

fn read(store: &IdentityStore) -> StoredState {
    store
        .read_state()
        .unwrap_or_else(|error| panic!("cannot read the test state: {error}"))
}

#[test]
fn without_consent_no_request_reaches_the_repository() {
    for (test, consent) in [
        ("certificate-undecided", Consent::Undecided),
        ("certificate-declined", Consent::Declined),
    ] {
        for reason in [CheckReason::Due, CheckReason::AskedByPerson] {
            let (store, files) = store_with(test, &consented(consent));
            let source = FakeSource::new(Metadata::Fails(TransferFailure::Unreachable));

            let report = run_update(&store, &source, &request(&store, reason, true));

            assert!(matches!(report.repository, RepositoryOutcome::NotWanted));
            assert!(
                source
                    .calls()
                    .iter()
                    .all(|call| *call == Call::InstalledPackage)
            );
            assert_eq!(read(&files), consented(consent));
        }
    }
}

#[test]
fn an_undecided_device_without_projection_app_keeps_the_generated_identity_offline() {
    let (store, files) = store_with("certificate-not-installed", &consented(Consent::Undecided));
    let source = FakeSource::new(Metadata::Fails(TransferFailure::Unreachable));

    let report = run_update(&store, &source, &request(&store, CheckReason::Due, false));

    assert!(matches!(report.installed, InstalledOutcome::NotInstalled));
    assert!(!report.replaced_identity());
    assert_eq!(source.calls(), [Call::InstalledPackage]);
    assert!(!files.has_identity_files());
}

#[test]
fn a_declined_consent_leaves_the_installed_projection_app_alone() {
    let (store, _files) = store_with(
        "certificate-declined-installed",
        &consented(Consent::Declined),
    );
    let source = FakeSource::new(Metadata::Fails(TransferFailure::Unreachable));

    let report = run_update(&store, &source, &request(&store, CheckReason::Due, true));

    assert!(matches!(report.installed, InstalledOutcome::NotWanted));
    assert_eq!(source.calls(), []);
}

#[test]
fn an_installed_package_without_an_identity_fails_without_asking_the_repository() {
    let directory = scratch_directory("certificate-installed-unreadable");
    let apk = directory.join("base.apk");
    fs::write(&apk, b"not an archive").unwrap_or_else(|error| panic!("{error}"));
    let (store, files) = store_with(
        "certificate-installed-unreadable-store",
        &consented(Consent::Undecided),
    );
    let mut source = FakeSource::new(Metadata::Fails(TransferFailure::Unreachable));
    source.installed = Some(apk);

    let report = run_update(&store, &source, &request(&store, CheckReason::Due, false));

    assert!(matches!(
        report.installed,
        InstalledOutcome::Failed(InstalledError::Extract(_))
    ));
    assert!(matches!(report.repository, RepositoryOutcome::NotWanted));
    assert_eq!(source.calls(), [Call::InstalledPackage]);
    assert!(!files.has_identity_files());
}

#[test]
fn an_unreachable_repository_fails_and_leaves_the_state_unchecked() {
    let (store, files) = store_with("certificate-unreachable", &consented(Consent::Allowed));
    let source = FakeSource::new(Metadata::Fails(TransferFailure::Unreachable));

    let report = run_update(
        &store,
        &source,
        &request(&store, CheckReason::AskedByPerson, false),
    );

    assert!(matches!(
        report.repository,
        RepositoryOutcome::Failed(UpdateError::FetchMetadata(TransferRefused(
            TransferFailure::Unreachable
        )))
    ));
    assert_eq!(
        source.calls(),
        [Call::InstalledPackage, Call::FetchMetadata]
    );
    assert_eq!(read(&files), consented(Consent::Allowed));
}

#[test]
fn unsigned_metadata_is_refused_before_anything_is_stored_or_downloaded() {
    let (store, files) = store_with("certificate-unsigned", &consented(Consent::Allowed));
    let source = FakeSource::new(Metadata::Answers(b"{\"time\":1900000000}\n".to_vec()));

    let report = run_update(&store, &source, &request(&store, CheckReason::Due, false));

    assert!(matches!(
        report.repository,
        RepositoryOutcome::Failed(UpdateError::Metadata(_))
    ));
    assert!(
        !source
            .calls()
            .iter()
            .any(|call| matches!(call, Call::Download { .. }))
    );
    assert_eq!(read(&files), consented(Consent::Allowed));
}

#[test]
fn a_consent_revoked_during_the_request_discards_its_answer() {
    let (store, files) = store_with(
        "certificate-revoked-during-fetch",
        &consented(Consent::Allowed),
    );
    let mut source = FakeSource::new(Metadata::Answers(b"{}\n".to_vec()));
    source.revoke_while_fetching = Some(store.clone());

    let report = run_update(
        &store,
        &source,
        &request(&store, CheckReason::AskedByPerson, false),
    );

    assert!(matches!(report.repository, RepositoryOutcome::Superseded));
    assert!(!report.replaced_identity());
    assert_eq!(
        source.calls(),
        [Call::InstalledPackage, Call::FetchMetadata]
    );
    assert_eq!(read(&files), consented(Consent::Declined));
}

#[test]
fn a_run_of_an_earlier_generation_asks_nothing() {
    let (store, files) = store_with(
        "certificate-earlier-generation",
        &consented(Consent::Allowed),
    );
    let source = FakeSource::new(Metadata::Fails(TransferFailure::Unreachable));
    let earlier = request(&store, CheckReason::AskedByPerson, false);
    store
        .with(super::GuardedStore::decline)
        .unwrap_or_else(|error| panic!("cannot decline in the test: {error}"));
    files
        .save_state(&consented(Consent::Allowed))
        .unwrap_or_else(|error| panic!("cannot allow again in the test: {error}"));

    let report: UpdateReport<TransferRefused> = run_update(&store, &source, &earlier);

    assert!(matches!(report.repository, RepositoryOutcome::Superseded));
    assert_eq!(source.calls(), [Call::InstalledPackage]);
}

#[test]
fn a_stored_identity_is_offered_regardless_of_consent() {
    for (test, consent) in [
        ("certificate-load-undecided", Consent::Undecided),
        ("certificate-load-allowed", Consent::Allowed),
        ("certificate-load-declined", Consent::Declined),
    ] {
        let (store, files) = store_holding_identity(test, "");
        files
            .save_state(&consented(consent))
            .unwrap_or_else(|error| panic!("cannot save the test state: {error}"));

        let (loaded, presence) =
            store.with(|guarded| (guarded.load_identity(), guarded.identity_presence()));

        match loaded {
            Ok(Some(_)) => {}
            Ok(None) => panic!("expected stored identity for {consent:?}"),
            Err(error) => panic!("cannot load the test identity: {error}"),
        }
        assert!(
            matches!(presence, Ok(IdentityPresence::Valid)),
            "{consent:?}"
        );
        assert!(files.has_identity_files(), "{consent:?}");
    }
}

#[test]
fn declining_with_an_unparsable_state_still_declines_and_keeps_the_identity() {
    let (store, files) = store_holding_identity("certificate-decline-unparsable", "consent = [");

    store
        .with(GuardedStore::decline)
        .unwrap_or_else(|error| panic!("cannot decline in the test: {error}"));

    assert!(files.has_identity_files());
    assert!(matches!(
        store.with(|guarded| guarded.identity_presence()),
        Ok(IdentityPresence::Valid)
    ));
    assert_eq!(read(&files), consented(Consent::Declined));
}

#[test]
fn removing_with_an_unparsable_state_still_deletes_the_identity_and_marks_removed() {
    let (store, files) = store_holding_identity("certificate-remove-unparsable", "consent = [");

    store
        .with(GuardedStore::remove_certificate)
        .unwrap_or_else(|error| panic!("cannot remove in the test: {error}"));

    assert!(!files.has_identity_files());
    assert!(matches!(
        store.with(|guarded| guarded.identity_presence()),
        Ok(IdentityPresence::Missing)
    ));
    assert_eq!(
        read(&files),
        StoredState {
            certificate_removed: true,
            ..StoredState::default()
        }
    );
}

#[test]
fn removing_the_certificate_keeps_consent_and_rollback_floor_and_ends_running_updates() {
    let (store, files) = store_holding_identity("certificate-remove", "");
    let checked = StoredState {
        consent: Consent::Allowed,
        last_verified_metadata_time: Some(NOW),
        last_checked_unix: Some(NOW),
        extracted_version_code: Some(161_000),
        extracted_version_name: Some("16.1".to_owned()),
        extracted_origin: Some(librehup_aap_identity::IdentityOrigin::GrapheneOsRepo),
        certificate_not_after_unix: Some(NOW + 1000),
        certificate_removed: false,
    };
    files
        .save_state(&checked)
        .unwrap_or_else(|error| panic!("cannot save the test state: {error}"));
    let running = request(&store, CheckReason::AskedByPerson, false);

    store
        .with(GuardedStore::remove_certificate)
        .unwrap_or_else(|error| panic!("cannot remove in the test: {error}"));

    assert_ne!(
        store.with(|guarded| guarded.generation()),
        running.generation
    );
    assert!(!files.has_identity_files());
    assert!(matches!(
        store.with(|guarded| guarded.identity_presence()),
        Ok(IdentityPresence::Missing)
    ));
    assert_eq!(
        read(&files),
        StoredState {
            consent: Consent::Allowed,
            last_verified_metadata_time: Some(NOW),
            last_checked_unix: Some(NOW),
            certificate_removed: true,
            ..StoredState::default()
        }
    );
}

#[test]
fn a_removed_certificate_does_not_reextract_or_redownload_on_a_due_check() {
    let (store, _files) = store_with(
        "certificate-removed-due",
        &StoredState {
            consent: Consent::Allowed,
            certificate_removed: true,
            ..StoredState::default()
        },
    );
    let source = FakeSource::new(Metadata::Fails(TransferFailure::Unreachable));

    let report = run_update(&store, &source, &request(&store, CheckReason::Due, true));

    assert!(matches!(report.installed, InstalledOutcome::NotWanted));
    assert!(matches!(report.repository, RepositoryOutcome::NotWanted));
    assert_eq!(source.calls(), []);
}

#[test]
fn allowing_clears_removed_flag_and_recovers_from_unparsable_state() {
    let (store, files) = store_with(
        "certificate-allow-removed",
        &StoredState {
            consent: Consent::Declined,
            last_verified_metadata_time: Some(NOW),
            certificate_removed: true,
            ..StoredState::default()
        },
    );

    store
        .with(GuardedStore::allow)
        .unwrap_or_else(|error| panic!("cannot allow in the test: {error}"));

    assert_eq!(
        read(&files),
        StoredState {
            consent: Consent::Allowed,
            last_verified_metadata_time: Some(NOW),
            certificate_removed: false,
            ..StoredState::default()
        }
    );

    let (unparsable_store, unparsable_files) =
        store_holding_identity("certificate-allow-unparsable", "consent = [");
    unparsable_store
        .with(GuardedStore::allow)
        .unwrap_or_else(|error| panic!("cannot allow with unparsable state: {error}"));
    assert_eq!(read(&unparsable_files), consented(Consent::Allowed));
}

#[test]
fn a_read_error_leaves_the_state_and_identity_untouched() {
    let directory = scratch_directory("certificate-read-error").join("aap-identity");
    let open = || {
        IdentityStore::new(directory.clone())
            .unwrap_or_else(|error| panic!("cannot open the test store: {error}"))
    };
    let files = open();
    for (name, bytes) in [
        ("certificate.der", CERTIFICATE_DER),
        ("private-key.der", PRIVATE_KEY_DER),
    ] {
        fs::write(directory.join(name), bytes)
            .unwrap_or_else(|error| panic!("cannot write the test {name}: {error}"));
    }
    let state_path = directory.join("state.toml");
    fs::create_dir(&state_path).unwrap_or_else(|error| panic!("cannot block state.toml: {error}"));
    let store = SharedIdentityStore::new(open());

    assert!(matches!(
        store.with(GuardedStore::allow),
        Err(StoreError::ReadState(_))
    ));
    assert!(matches!(
        store.with(GuardedStore::decline),
        Err(StoreError::ReadState(_))
    ));
    assert!(matches!(
        store.with(GuardedStore::remove_certificate),
        Err(StoreError::ReadState(_))
    ));
    assert!(state_path.is_dir());
    assert!(files.has_identity_files());
}

#[test]
fn declining_ends_the_running_update_and_keeps_the_identity_and_rest_of_the_state() {
    let (store, files) = store_holding_identity("certificate-decline", "");
    let checked = StoredState {
        last_verified_metadata_time: Some(NOW),
        last_checked_unix: Some(NOW),
        ..consented(Consent::Allowed)
    };
    files
        .save_state(&checked)
        .unwrap_or_else(|error| panic!("cannot save the test state: {error}"));
    let running = request(&store, CheckReason::AskedByPerson, false);

    store
        .with(GuardedStore::decline)
        .unwrap_or_else(|error| panic!("cannot decline in the test: {error}"));

    assert_ne!(
        store.with(|guarded| guarded.generation()),
        running.generation
    );
    assert_eq!(
        read(&files),
        StoredState {
            consent: Consent::Declined,
            ..checked
        }
    );
    assert!(files.has_identity_files());
    assert!(matches!(
        store.with(|guarded| guarded.identity_presence()),
        Ok(IdentityPresence::Valid)
    ));
}

fn failure_of(report: &UpdateReport<TransferRefused>) -> Option<CertificateFailure> {
    match &report.repository {
        RepositoryOutcome::Failed(error) => Some(error.failure()),
        RepositoryOutcome::NotWanted
        | RepositoryOutcome::Current
        | RepositoryOutcome::Replaced
        | RepositoryOutcome::Superseded => None,
    }
}

#[test]
fn a_failed_metadata_request_names_why_the_repository_gave_nothing() {
    let causes = [
        (
            TransferFailure::Unreachable,
            CertificateFailure::NetworkUnreachable,
        ),
        (
            TransferFailure::HttpStatus(503),
            CertificateFailure::HttpStatus(503),
        ),
        (
            TransferFailure::Oversized,
            CertificateFailure::MetadataUnverified,
        ),
        (TransferFailure::LocalFile, CertificateFailure::LocalStorage),
    ];
    for (refusal, cause) in causes {
        let store = store_with("certificate-cause", &consented(Consent::Allowed)).0;
        let source = FakeSource::new(Metadata::Fails(refusal));

        let report = run_update(
            &store,
            &source,
            &request(&store, CheckReason::AskedByPerson, false),
        );

        assert_eq!(failure_of(&report), Some(cause), "{refusal:?}");
    }
}

#[test]
fn unsigned_metadata_fails_as_unverified_metadata() {
    let store = store_with("certificate-unsigned-cause", &consented(Consent::Allowed)).0;
    let source = FakeSource::new(Metadata::Answers(b"{\"time\":1900000000}\n".to_vec()));

    let report = run_update(&store, &source, &request(&store, CheckReason::Due, false));

    assert_eq!(
        failure_of(&report),
        Some(CertificateFailure::MetadataUnverified)
    );
}

#[test]
fn each_failure_after_the_metadata_names_its_own_cause() {
    let download = |failure| UpdateError::Download {
        compressed: Some(TransferRefused(TransferFailure::Unreachable)),
        plain: TransferRefused(failure),
    };
    let causes: [(UpdateError<TransferRefused>, CertificateFailure); 11] = [
        (
            download(TransferFailure::HttpStatus(404)),
            CertificateFailure::HttpStatus(404),
        ),
        (
            download(TransferFailure::Oversized),
            CertificateFailure::DownloadUnverified,
        ),
        (
            UpdateError::SignerMismatch,
            CertificateFailure::SignerMismatch,
        ),
        (
            UpdateError::Extract(ExtractError::UnsupportedArchive),
            CertificateFailure::ExtractionUnsupported,
        ),
        (
            UpdateError::Extract(ExtractError::OpenApk(io::Error::other("the file is gone"))),
            CertificateFailure::LocalStorage,
        ),
        (
            UpdateError::VerifyDownload(VerifyError::Open(io::Error::other("the file is gone"))),
            CertificateFailure::LocalStorage,
        ),
        (
            UpdateError::VerifyDownload(VerifyError::ReadMetadata(io::Error::other(
                "the size is unreadable",
            ))),
            CertificateFailure::LocalStorage,
        ),
        (
            UpdateError::VerifyDownload(VerifyError::Read(io::Error::other(
                "the content is unreadable",
            ))),
            CertificateFailure::LocalStorage,
        ),
        (
            UpdateError::VerifyDownload(VerifyError::SizeMismatch {
                expected: 2,
                actual: 1,
            }),
            CertificateFailure::DownloadUnverified,
        ),
        (
            UpdateError::VerifyDownload(VerifyError::DigestMismatch),
            CertificateFailure::DownloadUnverified,
        ),
        (
            UpdateError::CheckSigner(TransferRefused(TransferFailure::LocalFile)),
            CertificateFailure::Internal,
        ),
    ];
    for (error, cause) in causes {
        assert_eq!(error.failure(), cause, "{error}");
    }
}

#[test]
fn a_corrupt_stored_identity_is_reported_corrupt_preserves_consent_and_allows_recovery() {
    let directory = scratch_directory("certificate-corrupt-identity").join("aap-identity");
    let open = || {
        IdentityStore::new(directory.clone())
            .unwrap_or_else(|error| panic!("cannot open the test store: {error}"))
    };
    let state = StoredState {
        consent: Consent::Allowed,
        last_checked_unix: Some(NOW),
        ..StoredState::default()
    };
    let files = open();
    files
        .save_state(&state)
        .unwrap_or_else(|error| panic!("cannot save the test state: {error}"));
    for (name, bytes) in [
        ("certificate.der", b"not-der".as_slice()),
        ("private-key.der", PRIVATE_KEY_DER),
    ] {
        fs::write(directory.join(name), bytes)
            .unwrap_or_else(|error| panic!("cannot write the test {name}: {error}"));
    }
    let store = SharedIdentityStore::new(open());

    let presence = store
        .with(|guarded| guarded.identity_presence())
        .unwrap_or_else(|error| panic!("corrupt identity should not fail storage: {error}"));
    assert!(matches!(
        presence,
        IdentityPresence::Corrupt(StoreError::InvalidIdentity(_) | StoreError::Certificate(_))
    ));
    assert!(!presence.is_valid());
    assert_eq!(
        UpdateRuns::default().status(&state, presence.is_valid(), false),
        VehicleCertificateStatus::Needed {
            updates_allowed: true,
            rejected_by_vehicle: false,
        }
    );

    let source = FakeSource::new(Metadata::Fails(TransferFailure::Unreachable));
    let report = run_update(&store, &source, &request(&store, CheckReason::Due, false));
    assert!(matches!(report.installed, InstalledOutcome::NotInstalled));
    assert!(matches!(
        report.repository,
        RepositoryOutcome::Failed(UpdateError::FetchMetadata(_))
    ));
    assert_eq!(
        source.calls(),
        [Call::InstalledPackage, Call::FetchMetadata]
    );

    fs::remove_file(directory.join("certificate.der"))
        .unwrap_or_else(|error| panic!("cannot remove certificate.der: {error}"));
    assert!(matches!(
        store.with(|guarded| guarded.identity_presence()),
        Ok(IdentityPresence::Corrupt(StoreError::IncompletePair))
    ));
}

#[test]
fn an_unreadable_identity_file_propagates_a_storage_error() {
    let directory = scratch_directory("certificate-unreadable-identity").join("aap-identity");
    let open = || {
        IdentityStore::new(directory.clone())
            .unwrap_or_else(|error| panic!("cannot open the test store: {error}"))
    };
    let files = open();
    files
        .save_state(&consented(Consent::Allowed))
        .unwrap_or_else(|error| panic!("cannot save the test state: {error}"));
    fs::create_dir(directory.join("certificate.der"))
        .unwrap_or_else(|error| panic!("cannot create blocking directory: {error}"));
    let store = SharedIdentityStore::new(open());

    assert!(matches!(
        store.with(|guarded| guarded.identity_presence()),
        Err(StoreError::ReadCertificate(_))
    ));

    let source = FakeSource::new(Metadata::Fails(TransferFailure::Unreachable));
    let report = run_update(
        &store,
        &source,
        &request(&store, CheckReason::AskedByPerson, false),
    );
    assert!(matches!(
        report.installed,
        InstalledOutcome::Failed(InstalledError::ReadState(_))
    ));
    assert!(matches!(
        report.repository,
        RepositoryOutcome::Failed(UpdateError::ReadState(_))
    ));
    assert_eq!(failure_of(&report), Some(CertificateFailure::LocalStorage));
    assert_eq!(source.calls(), []);
}

#[test]
fn declining_after_an_update_extracted_keeps_the_saved_identity_and_report_marks_it_replaced() {
    let (store, _) = store_holding_identity("certificate-decline-after-replace", "");
    let extracted: UpdateReport<TransferRefused> = UpdateReport {
        installed: InstalledOutcome::Extracted,
        repository: RepositoryOutcome::Superseded,
    };
    let replaced: UpdateReport<TransferRefused> = UpdateReport {
        installed: InstalledOutcome::NotWanted,
        repository: RepositoryOutcome::Replaced,
    };
    let superseded: UpdateReport<TransferRefused> = UpdateReport {
        installed: InstalledOutcome::NotWanted,
        repository: RepositoryOutcome::Superseded,
    };
    let before = store.with(|guarded| guarded.generation());

    store
        .with(GuardedStore::decline)
        .unwrap_or_else(|error| panic!("cannot decline in the test: {error}"));

    assert_ne!(store.with(|guarded| guarded.generation()), before);
    assert!(extracted.replaced_identity());
    assert!(replaced.replaced_identity());
    assert!(!superseded.replaced_identity());
    assert!(matches!(
        store.with(|guarded| guarded.identity_presence()),
        Ok(IdentityPresence::Valid)
    ));
}
