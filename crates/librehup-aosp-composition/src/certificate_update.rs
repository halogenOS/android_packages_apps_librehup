// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use librehup_aap_identity::{
    CertificateFailure, Consent, ExtractError, ExtractedIdentity, GearheadRelease, IdentityOrigin,
    IdentityStore, LoadedIdentity, MetadataError, StoreError, StoredState, VerifyError,
    extract_from_apk_file, should_download_release, verify_and_parse_metadata, verify_file_sha256,
};

use crate::vehicle_certificate::{CheckReason, removed, wants_installed_package};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TransferFailure {
    Unreachable,
    HttpStatus(u16),
    Oversized,
    LocalFile,
}

impl Display for TransferFailure {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unreachable => formatter.write_str("the app repository is unreachable"),
            Self::HttpStatus(status) => {
                write!(formatter, "the app repository answered HTTP {status}")
            }
            Self::Oversized => formatter.write_str("the answer of the app repository is too large"),
            Self::LocalFile => formatter.write_str("cannot write the downloaded file"),
        }
    }
}

pub(crate) trait SourceError: StdError + 'static {
    fn transfer_failure(&self) -> Option<TransferFailure>;
}

pub(crate) trait CertificateSource {
    type Error: SourceError;
    type Download: AsRef<Path>;

    fn installed_package(&self) -> Result<Option<PathBuf>, Self::Error>;

    fn fetch_metadata(&self) -> Result<Vec<u8>, Self::Error>;

    fn download(
        &self,
        url: &str,
        compression: Compression,
        limits: DownloadLimits,
    ) -> Result<Self::Download, Self::Error>;

    fn is_signed_by_projection_signer(&self, apk: &Path) -> Result<bool, Self::Error>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Compression {
    Gzip,
    Plain,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DownloadLimits {
    pub(crate) wire: u64,
    pub(crate) output: u64,
}

#[derive(Clone)]
pub(crate) struct SharedIdentityStore(Arc<Mutex<GuardedStore>>);

pub(crate) struct GuardedStore {
    store: IdentityStore,
    generation: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Generation(u64);

impl SharedIdentityStore {
    pub(crate) fn new(store: IdentityStore) -> Self {
        Self(Arc::new(Mutex::new(GuardedStore {
            store,
            generation: 0,
        })))
    }

    pub(crate) fn with<T>(&self, use_store: impl FnOnce(&mut GuardedStore) -> T) -> T {
        use_store(&mut self.lock())
    }

    fn lock(&self) -> MutexGuard<'_, GuardedStore> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[derive(Debug)]
pub(crate) enum IdentityPresence {
    Valid,
    Missing,
    Corrupt(StoreError),
}

impl IdentityPresence {
    pub(crate) const fn is_valid(&self) -> bool {
        matches!(self, Self::Valid)
    }
}

impl GuardedStore {
    pub(crate) const fn generation(&self) -> Generation {
        Generation(self.generation)
    }

    pub(crate) fn read_state(&self) -> Result<StoredState, StoreError> {
        self.store.read_state()
    }

    pub(crate) fn identity_presence(&self) -> Result<IdentityPresence, StoreError> {
        match self.load_identity() {
            Ok(Some(_)) => Ok(IdentityPresence::Valid),
            Ok(None) => Ok(IdentityPresence::Missing),
            Err(
                error @ (StoreError::IncompletePair
                | StoreError::InvalidIdentity(_)
                | StoreError::Certificate(_)),
            ) => Ok(IdentityPresence::Corrupt(error)),
            Err(error) => Err(error),
        }
    }

    pub(crate) fn load_identity(&self) -> Result<Option<LoadedIdentity>, StoreError> {
        self.store.load_identity()
    }

    fn change_state(
        &self,
        change: impl FnOnce(&StoredState) -> StoredState,
    ) -> Result<StoredState, StoreError> {
        let changed = change(&self.store.read_state()?);
        self.store.save_state(&changed)?;
        Ok(changed)
    }

    pub(crate) fn allow(&mut self) -> Result<(), StoreError> {
        let base = self.read_state_or_default_if_unparsable()?;
        self.store.save_state(&StoredState {
            consent: Consent::Allowed,
            certificate_removed: false,
            ..base
        })
    }

    pub(crate) fn remove_certificate(&mut self) -> Result<(), StoreError> {
        self.generation = self.generation.wrapping_add(1);
        let base = self.read_state_or_default_if_unparsable()?;
        self.store.save_state(&removed(&base))?;
        self.store.remove_identity()
    }

    pub(crate) fn decline(&mut self) -> Result<(), StoreError> {
        self.generation = self.generation.wrapping_add(1);
        let base = self.read_state_or_default_if_unparsable()?;
        self.store.save_state(&StoredState {
            consent: Consent::Declined,
            ..base
        })
    }

    fn read_state_or_default_if_unparsable(&self) -> Result<StoredState, StoreError> {
        match self.store.read_state() {
            Ok(state) => Ok(state),
            Err(StoreError::ParseState(_)) => Ok(StoredState::default()),
            Err(error) => Err(error),
        }
    }

    fn is_current(&self, generation: Generation) -> bool {
        self.generation() == generation
    }
}

pub(crate) struct UpdateRequest {
    pub(crate) generation: Generation,
    pub(crate) reason: CheckReason,
    pub(crate) rejected_by_vehicle: bool,
    pub(crate) now_unix: u64,
}

#[derive(Debug)]
pub(crate) struct UpdateReport<E> {
    pub(crate) installed: InstalledOutcome<E>,
    pub(crate) repository: RepositoryOutcome<E>,
}

impl<E> UpdateReport<E> {
    pub(crate) const fn replaced_identity(&self) -> bool {
        matches!(self.installed, InstalledOutcome::Extracted)
            || matches!(self.repository, RepositoryOutcome::Replaced)
    }
}

#[derive(Debug)]
pub(crate) enum InstalledOutcome<E> {
    NotWanted,
    NotInstalled,
    Extracted,
    Superseded,
    Failed(InstalledError<E>),
}

#[derive(Debug)]
pub(crate) enum RepositoryOutcome<E> {
    NotWanted,
    Current,
    Replaced,
    Superseded,
    Failed(UpdateError<E>),
}

pub(crate) fn run_update<S: CertificateSource>(
    store: &SharedIdentityStore,
    source: &S,
    request: &UpdateRequest,
) -> UpdateReport<S::Error> {
    let installed = take_installed(store, source, request.generation);
    let repository = match update_from_repository(store, source, request) {
        Ok(outcome) => outcome,
        Err(error) => RepositoryOutcome::Failed(error),
    };
    UpdateReport {
        installed,
        repository,
    }
}

fn take_installed<S: CertificateSource>(
    store: &SharedIdentityStore,
    source: &S,
    generation: Generation,
) -> InstalledOutcome<S::Error> {
    let wanted = store.with(|guarded| {
        let state = guarded.read_state()?;
        let has_identity = guarded.identity_presence()?.is_valid();
        Ok::<_, StoreError>(wants_installed_package(&state, has_identity))
    });
    match wanted {
        Ok(true) => {}
        Ok(false) => return InstalledOutcome::NotWanted,
        Err(error) => return InstalledOutcome::Failed(InstalledError::ReadState(error)),
    }
    let path = match source.installed_package() {
        Ok(Some(path)) => path,
        Ok(None) => return InstalledOutcome::NotInstalled,
        Err(error) => return InstalledOutcome::Failed(InstalledError::Find(error)),
    };
    let extracted = match extract_from_apk_file(&path) {
        Ok(extracted) => extracted,
        Err(error) => return InstalledOutcome::Failed(InstalledError::Extract(error)),
    };
    store.with(|guarded| {
        if !guarded.is_current(generation) {
            return InstalledOutcome::Superseded;
        }
        let wanted = match (guarded.read_state(), guarded.identity_presence()) {
            (Ok(state), Ok(presence)) => wants_installed_package(&state, presence.is_valid()),
            (Err(error), _) | (_, Err(error)) => {
                return InstalledOutcome::Failed(InstalledError::ReadState(error));
            }
        };
        if !wanted {
            return InstalledOutcome::Superseded;
        }
        match save_extracted(guarded, &extracted, Extraction::InstalledPackage) {
            Ok(()) => InstalledOutcome::Extracted,
            Err(error) => InstalledOutcome::Failed(InstalledError::Save(error)),
        }
    })
}

fn update_from_repository<S: CertificateSource>(
    store: &SharedIdentityStore,
    source: &S,
    request: &UpdateRequest,
) -> Result<RepositoryOutcome<S::Error>, UpdateError<S::Error>> {
    let (state, has_identity) = store.with(|guarded| {
        let state = guarded.read_state().map_err(UpdateError::ReadState)?;
        let has_identity = guarded
            .identity_presence()
            .map_err(UpdateError::ReadState)?
            .is_valid();
        Ok((state, has_identity))
    })?;
    if !request.reason.wants_repository(
        &state,
        has_identity,
        request.now_unix,
        request.rejected_by_vehicle,
    ) {
        return Ok(RepositoryOutcome::NotWanted);
    }
    let Some(raw) = with_consent(store, request.generation, || source.fetch_metadata())? else {
        return Ok(RepositoryOutcome::Superseded);
    };
    let raw = raw.map_err(UpdateError::FetchMetadata)?;
    let release = verify_and_parse_metadata(&raw, state.last_verified_metadata_time.unwrap_or(0))
        .map_err(UpdateError::Metadata)?;
    let Some(state) = while_consented(store, request.generation, |guarded| {
        guarded
            .change_state(|state| StoredState {
                last_verified_metadata_time: Some(release.metadata_time()),
                last_checked_unix: Some(request.now_unix),
                ..state.clone()
            })
            .map_err(UpdateError::SaveState)
    })?
    else {
        return Ok(RepositoryOutcome::Superseded);
    };
    if !should_download_release(
        &state,
        has_identity,
        &release,
        request.now_unix,
        request.rejected_by_vehicle,
    ) {
        return Ok(RepositoryOutcome::Current);
    }
    let Some(apk) = download_base_apk(store, source, request.generation, &release)? else {
        return Ok(RepositoryOutcome::Superseded);
    };
    let extracted = extract_verified(source, apk.as_ref(), &release)?;
    let saved = while_consented(store, request.generation, |guarded| {
        save_extracted(guarded, &extracted, Extraction::Repository(&release))
            .map_err(UpdateError::Save)
    })?;
    drop(apk);
    Ok(saved.map_or(RepositoryOutcome::Superseded, |()| {
        RepositoryOutcome::Replaced
    }))
}

fn download_base_apk<S: CertificateSource>(
    store: &SharedIdentityStore,
    source: &S,
    generation: Generation,
    release: &GearheadRelease,
) -> Result<Option<S::Download>, UpdateError<S::Error>> {
    let mut compressed_failure = None;
    if let (Some(url), Some(wire)) = (release.base_apk_gz_url(), release.base_apk_gz_size()) {
        let limits = DownloadLimits {
            wire,
            output: release.base_apk_size(),
        };
        let Some(downloaded) = with_consent(store, generation, || {
            source.download(&url, Compression::Gzip, limits)
        })?
        else {
            return Ok(None);
        };
        match downloaded {
            Ok(apk) => return Ok(Some(apk)),
            Err(error) => compressed_failure = Some(error),
        }
    }
    let Some(downloaded) = with_consent(store, generation, || {
        source.download(
            &release.base_apk_url(),
            Compression::Plain,
            DownloadLimits {
                wire: release.base_apk_size(),
                output: release.base_apk_size(),
            },
        )
    })?
    else {
        return Ok(None);
    };
    downloaded.map(Some).map_err(|plain| UpdateError::Download {
        compressed: compressed_failure,
        plain,
    })
}

fn extract_verified<S: CertificateSource>(
    source: &S,
    apk: &Path,
    release: &GearheadRelease,
) -> Result<ExtractedIdentity, UpdateError<S::Error>> {
    verify_file_sha256(apk, release.base_apk_sha256(), release.base_apk_size())
        .map_err(UpdateError::VerifyDownload)?;
    if !source
        .is_signed_by_projection_signer(apk)
        .map_err(UpdateError::CheckSigner)?
    {
        return Err(UpdateError::SignerMismatch);
    }
    extract_from_apk_file(apk).map_err(UpdateError::Extract)
}

fn with_consent<T, E>(
    store: &SharedIdentityStore,
    generation: Generation,
    network: impl FnOnce() -> T,
) -> Result<Option<T>, UpdateError<E>> {
    if while_consented(store, generation, |_| Ok(()))?.is_none() {
        return Ok(None);
    }
    let answer = network();
    Ok(while_consented(store, generation, |_| Ok(()))?.map(|()| answer))
}

fn while_consented<T, E>(
    store: &SharedIdentityStore,
    generation: Generation,
    change: impl FnOnce(&mut GuardedStore) -> Result<T, UpdateError<E>>,
) -> Result<Option<T>, UpdateError<E>> {
    store.with(|guarded| {
        let state = guarded.read_state().map_err(UpdateError::ReadState)?;
        if guarded.is_current(generation) && state.consent == Consent::Allowed {
            change(guarded).map(Some)
        } else {
            Ok(None)
        }
    })
}

#[derive(Clone, Copy)]
enum Extraction<'a> {
    InstalledPackage,
    Repository(&'a GearheadRelease),
}

fn save_extracted(
    guarded: &GuardedStore,
    extracted: &ExtractedIdentity,
    extraction: Extraction<'_>,
) -> Result<(), StoreError> {
    guarded.store.save_identity(extracted)?;
    let (origin, version_code, version_name) = match extraction {
        Extraction::InstalledPackage => (IdentityOrigin::InstalledPackage, None, None),
        Extraction::Repository(release) => (
            IdentityOrigin::GrapheneOsRepo,
            Some(release.version_code()),
            Some(release.version_name().to_owned()),
        ),
    };
    guarded
        .change_state(|state| StoredState {
            extracted_version_code: version_code,
            extracted_version_name: version_name,
            extracted_origin: Some(origin),
            certificate_not_after_unix: Some(extracted.not_after_unix()),
            certificate_removed: false,
            ..state.clone()
        })
        .map(drop)
}

#[derive(Debug)]
pub(crate) enum InstalledError<E> {
    ReadState(StoreError),
    Find(E),
    Extract(ExtractError),
    Save(StoreError),
}

impl<E> Display for InstalledError<E> {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::ReadState(_) => "cannot read the stored certificate state",
            Self::Find(_) => "cannot look for the installed projection app",
            Self::Extract(_) => "cannot extract the certificate of the installed projection app",
            Self::Save(_) => "cannot store the certificate of the installed projection app",
        })
    }
}

impl<E: StdError + 'static> StdError for InstalledError<E> {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::ReadState(error) | Self::Save(error) => Some(error),
            Self::Find(error) => Some(error),
            Self::Extract(error) => Some(error),
        }
    }
}

#[derive(Debug)]
pub(crate) enum UpdateError<E> {
    ReadState(StoreError),
    FetchMetadata(E),
    Metadata(MetadataError),
    SaveState(StoreError),
    Download { compressed: Option<E>, plain: E },
    VerifyDownload(VerifyError),
    CheckSigner(E),
    SignerMismatch,
    Extract(ExtractError),
    Save(StoreError),
}

impl<E: SourceError> UpdateError<E> {
    pub(crate) fn failure(&self) -> CertificateFailure {
        match self {
            Self::ReadState(_)
            | Self::SaveState(_)
            | Self::Save(_)
            | Self::VerifyDownload(
                VerifyError::Open(_) | VerifyError::ReadMetadata(_) | VerifyError::Read(_),
            )
            | Self::Extract(ExtractError::OpenApk(_)) => CertificateFailure::LocalStorage,
            Self::FetchMetadata(error) => {
                transfer_failure(error, CertificateFailure::MetadataUnverified)
            }
            Self::Download { plain, .. } => {
                transfer_failure(plain, CertificateFailure::DownloadUnverified)
            }
            Self::Metadata(_) => CertificateFailure::MetadataUnverified,
            Self::VerifyDownload(
                VerifyError::SizeMismatch { .. } | VerifyError::DigestMismatch,
            ) => CertificateFailure::DownloadUnverified,
            Self::CheckSigner(_) => CertificateFailure::Internal,
            Self::SignerMismatch => CertificateFailure::SignerMismatch,
            Self::Extract(
                ExtractError::Archive(_)
                | ExtractError::UnsupportedArchive
                | ExtractError::InvalidIdentity(_)
                | ExtractError::Certificate(_),
            ) => CertificateFailure::ExtractionUnsupported,
        }
    }
}

fn transfer_failure(error: &impl SourceError, oversized: CertificateFailure) -> CertificateFailure {
    match error.transfer_failure() {
        Some(TransferFailure::Unreachable) => CertificateFailure::NetworkUnreachable,
        Some(TransferFailure::HttpStatus(status)) => CertificateFailure::HttpStatus(status),
        Some(TransferFailure::Oversized) => oversized,
        Some(TransferFailure::LocalFile) => CertificateFailure::LocalStorage,
        None => CertificateFailure::Internal,
    }
}

impl<E: Display> Display for UpdateError<E> {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ReadState(_) => formatter.write_str("cannot read the stored certificate state"),
            Self::FetchMetadata(_) => formatter.write_str("cannot fetch the repository metadata"),
            Self::Metadata(_) => formatter.write_str("the repository metadata is not usable"),
            Self::SaveState(_) => formatter.write_str("cannot store the verified metadata state"),
            Self::Download {
                compressed: Some(compressed),
                ..
            } => write!(
                formatter,
                "cannot download the base APK, compressed ({compressed}) or uncompressed"
            ),
            Self::Download {
                compressed: None, ..
            } => formatter.write_str("cannot download the base APK"),
            Self::VerifyDownload(_) => {
                formatter.write_str("the downloaded base APK does not match the metadata")
            }
            Self::CheckSigner(_) => {
                formatter.write_str("cannot read the signer of the downloaded base APK")
            }
            Self::SignerMismatch => {
                formatter.write_str("the downloaded base APK has an unexpected signature")
            }
            Self::Extract(_) => {
                formatter.write_str("cannot extract the certificate of the downloaded base APK")
            }
            Self::Save(_) => formatter.write_str("cannot store the downloaded certificate"),
        }
    }
}

impl<E: StdError + 'static> StdError for UpdateError<E> {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::ReadState(error) | Self::SaveState(error) | Self::Save(error) => Some(error),
            Self::FetchMetadata(error) | Self::CheckSigner(error) => Some(error),
            Self::Download { plain, .. } => Some(plain),
            Self::Metadata(error) => Some(error),
            Self::VerifyDownload(error) => Some(error),
            Self::Extract(error) => Some(error),
            Self::SignerMismatch => None,
        }
    }
}

#[cfg(test)]
mod tests;
