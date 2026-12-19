// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::fs::{self, DirBuilder, File, OpenOptions, Permissions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use librehup_aap_protocol::{Identity, SetupError};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::extract::{CertificateParseError, ExtractedIdentity, certificate_not_after_unix};
use crate::metadata::GearheadRelease;
use crate::tls_identity::{build_tls_identity, validate_tls_identity};
use crate::{EXPIRY_RENEWAL_LEAD_SECS, UPDATE_CHECK_INTERVAL_SECS};

const DIRECTORY_MODE: u32 = 0o700;
const FILE_MODE: u32 = 0o600;
const CERTIFICATE_FILE: &str = "certificate.der";
const PRIVATE_KEY_FILE: &str = "private-key.der";
const STATE_FILE: &str = "state.toml";
const TEMPORARY_EXTENSION: &str = "new";

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Consent {
    #[default]
    Undecided,
    Allowed,
    Declined,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IdentityOrigin {
    GrapheneOsRepo,
    InstalledPackage,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct StoredState {
    pub consent: Consent,
    pub last_verified_metadata_time: Option<u64>,
    pub last_checked_unix: Option<u64>,
    pub extracted_version_code: Option<u64>,
    pub extracted_version_name: Option<String>,
    pub extracted_origin: Option<IdentityOrigin>,
    pub certificate_not_after_unix: Option<u64>,
    pub certificate_removed: bool,
}

#[derive(Debug)]
pub struct LoadedIdentity {
    pub identity: Identity,
    pub not_after_unix: u64,
}

#[derive(Debug)]
pub enum StoreError {
    CreateDirectory(io::Error),
    RestrictDirectory(io::Error),
    RemoveStaleTemporaryFile(io::Error),
    CreateTemporaryFile(io::Error),
    WriteTemporaryFile(io::Error),
    PlaceFile(io::Error),
    RestrictFile(io::Error),
    RemoveTemporaryFileAfterFailure {
        failure: Box<StoreError>,
        cleanup: io::Error,
    },
    SyncDirectory(io::Error),
    ReadCertificate(io::Error),
    ReadPrivateKey(io::Error),
    IncompletePair,
    InvalidIdentity(SetupError),
    Certificate(CertificateParseError),
    RemoveFile(io::Error),
    ReadState(io::Error),
    ParseState(toml::de::Error),
    SerializeState(toml::ser::Error),
}

impl Display for StoreError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        let operation = match self {
            Self::RemoveTemporaryFileAfterFailure { failure, cleanup } => {
                return write!(
                    formatter,
                    "{failure}, and cannot remove the temporary file it left: {cleanup}"
                );
            }
            Self::CreateDirectory(_) => "cannot create the identity directory",
            Self::RestrictDirectory(_) => "cannot make the identity directory private",
            Self::RemoveStaleTemporaryFile(_) => "cannot remove a leftover temporary file",
            Self::CreateTemporaryFile(_) => "cannot create a temporary identity file",
            Self::WriteTemporaryFile(_) => "cannot write a temporary identity file",
            Self::PlaceFile(_) => "cannot move a written file into place",
            Self::RestrictFile(_) => "cannot make an identity file private",
            Self::SyncDirectory(_) => "cannot flush the identity directory to storage",
            Self::ReadCertificate(_) => "cannot read the stored certificate",
            Self::ReadPrivateKey(_) => "cannot read the stored private key",
            Self::IncompletePair => "only one of the stored certificate and private key exists",
            Self::InvalidIdentity(_) => {
                "the certificate and private key do not form a TLS identity"
            }
            Self::Certificate(_) => "cannot read the stored certificate expiry",
            Self::RemoveFile(_) => "cannot remove a stored identity file",
            Self::ReadState(_) => "cannot read the stored identity state",
            Self::ParseState(_) => "cannot parse the stored identity state",
            Self::SerializeState(_) => "cannot serialize the identity state",
        };
        formatter.write_str(operation)
    }
}

impl StdError for StoreError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::CreateDirectory(error)
            | Self::RestrictDirectory(error)
            | Self::RemoveStaleTemporaryFile(error)
            | Self::CreateTemporaryFile(error)
            | Self::WriteTemporaryFile(error)
            | Self::PlaceFile(error)
            | Self::RestrictFile(error)
            | Self::SyncDirectory(error)
            | Self::ReadCertificate(error)
            | Self::ReadPrivateKey(error)
            | Self::RemoveFile(error)
            | Self::ReadState(error) => Some(error),
            Self::RemoveTemporaryFileAfterFailure { failure, .. } => Some(failure.as_ref()),
            Self::IncompletePair => None,
            Self::InvalidIdentity(error) => Some(error),
            Self::Certificate(error) => Some(error),
            Self::ParseState(error) => Some(error),
            Self::SerializeState(error) => Some(error),
        }
    }
}

pub struct IdentityStore {
    directory: PathBuf,
}

impl IdentityStore {
    /// # Errors
    /// Returns failures to create the directory or restrict its permissions.
    pub fn new(directory: PathBuf) -> Result<Self, StoreError> {
        DirBuilder::new()
            .recursive(true)
            .mode(DIRECTORY_MODE)
            .create(&directory)
            .map_err(StoreError::CreateDirectory)?;
        fs::set_permissions(&directory, Permissions::from_mode(DIRECTORY_MODE))
            .map_err(StoreError::RestrictDirectory)?;
        Ok(Self { directory })
    }

    /// # Errors
    /// Rejects an invalid identity before touching storage and returns write failures.
    pub fn save_identity(&self, extracted: &ExtractedIdentity) -> Result<(), StoreError> {
        validate_tls_identity(
            extracted.certificate_der(),
            extracted.private_key_pkcs8_der(),
        )
        .map_err(StoreError::InvalidIdentity)?;
        let certificate = self.private_file(CERTIFICATE_FILE);
        let private_key = self.private_file(PRIVATE_KEY_FILE);
        certificate.write_temporary(extracted.certificate_der())?;
        private_key
            .write_temporary(extracted.private_key_pkcs8_der())
            .map_err(|failure| certificate.remove_temporary_after(failure))?;
        certificate
            .place()
            .and_then(|()| private_key.place())
            .map_err(|failure| {
                private_key.remove_temporary_after(certificate.remove_temporary_after(failure))
            })?;
        self.sync_directory()
    }

    /// # Errors
    /// Returns read failures, [`StoreError::IncompletePair`] when only one file exists and
    /// failures to validate the stored pair.
    pub fn load_identity(&self) -> Result<Option<LoadedIdentity>, StoreError> {
        let certificate_der = read_if_present(&self.certificate_path(), |length| vec![0; length])
            .map_err(StoreError::ReadCertificate)?;
        let private_key_der = read_if_present(&self.private_key_path(), |length| {
            Zeroizing::new(vec![0; length])
        })
        .map_err(StoreError::ReadPrivateKey)?;
        let (certificate_der, private_key_der) = match (certificate_der, private_key_der) {
            (None, None) => return Ok(None),
            (Some(certificate), Some(private_key)) => (certificate, private_key),
            (Some(_), None) | (None, Some(_)) => return Err(StoreError::IncompletePair),
        };
        let identity = build_tls_identity(&certificate_der, &private_key_der)
            .map_err(StoreError::InvalidIdentity)?;
        let not_after_unix =
            certificate_not_after_unix(&certificate_der).map_err(StoreError::Certificate)?;
        Ok(Some(LoadedIdentity {
            identity,
            not_after_unix,
        }))
    }

    #[must_use]
    pub fn has_identity_files(&self) -> bool {
        self.certificate_path().is_file() && self.private_key_path().is_file()
    }

    /// # Errors
    /// Returns failures to delete either file. A file that is already gone counts as deleted.
    pub fn remove_identity(&self) -> Result<(), StoreError> {
        for file in [
            self.private_file(PRIVATE_KEY_FILE),
            self.private_file(CERTIFICATE_FILE),
        ] {
            remove_if_present(&file.path).map_err(StoreError::RemoveFile)?;
            remove_if_present(&file.temporary).map_err(StoreError::RemoveFile)?;
        }
        self.sync_directory()
    }

    /// # Errors
    /// Returns failures to read or parse the state file.
    pub fn read_state(&self) -> Result<StoredState, StoreError> {
        match fs::read_to_string(self.directory.join(STATE_FILE)) {
            Ok(text) => toml::from_str(&text).map_err(StoreError::ParseState),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(StoredState::default()),
            Err(error) => Err(StoreError::ReadState(error)),
        }
    }

    /// # Errors
    /// Returns failures to serialize or write the state.
    pub fn save_state(&self, state: &StoredState) -> Result<(), StoreError> {
        let text = toml::to_string(state).map_err(StoreError::SerializeState)?;
        let file = self.private_file(STATE_FILE);
        file.write_temporary(text.as_bytes())?;
        file.place()
            .map_err(|failure| file.remove_temporary_after(failure))?;
        self.sync_directory()
    }

    fn certificate_path(&self) -> PathBuf {
        self.directory.join(CERTIFICATE_FILE)
    }

    fn private_key_path(&self) -> PathBuf {
        self.directory.join(PRIVATE_KEY_FILE)
    }

    fn private_file(&self, name: &str) -> PrivateFile {
        let path = self.directory.join(name);
        let temporary = path.with_added_extension(TEMPORARY_EXTENSION);
        PrivateFile { path, temporary }
    }

    fn sync_directory(&self) -> Result<(), StoreError> {
        File::open(&self.directory)
            .and_then(|directory| directory.sync_all())
            .map_err(StoreError::SyncDirectory)
    }
}

struct PrivateFile {
    path: PathBuf,
    temporary: PathBuf,
}

impl PrivateFile {
    fn write_temporary(&self, bytes: &[u8]) -> Result<(), StoreError> {
        remove_if_present(&self.temporary).map_err(StoreError::RemoveStaleTemporaryFile)?;
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(FILE_MODE)
            .open(&self.temporary)
            .map_err(StoreError::CreateTemporaryFile)?;
        let written = file.write_all(bytes).and_then(|()| file.sync_all());
        drop(file);
        written.map_err(|error| self.remove_temporary_after(StoreError::WriteTemporaryFile(error)))
    }

    fn place(&self) -> Result<(), StoreError> {
        fs::rename(&self.temporary, &self.path).map_err(StoreError::PlaceFile)?;
        fs::set_permissions(&self.path, Permissions::from_mode(FILE_MODE))
            .map_err(StoreError::RestrictFile)
    }

    fn remove_temporary_after(&self, failure: StoreError) -> StoreError {
        match remove_if_present(&self.temporary) {
            Ok(()) => failure,
            Err(cleanup) => StoreError::RemoveTemporaryFileAfterFailure {
                failure: Box::new(failure),
                cleanup,
            },
        }
    }
}

fn read_if_present<B: AsMut<[u8]>>(
    path: &Path,
    allocate: impl FnOnce(usize) -> B,
) -> io::Result<Option<B>> {
    let mut file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let length = usize::try_from(file.metadata()?.len()).map_err(io::Error::other)?;
    let mut buffer = allocate(length);
    file.read_exact(buffer.as_mut())?;
    let mut trailing = [0_u8; 1];
    if file.read(&mut trailing)? != 0 {
        return Err(io::Error::other("the file grew while it was read"));
    }
    Ok(Some(buffer))
}

fn remove_if_present(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        removed => removed,
    }
}

#[must_use]
pub fn should_check_for_update(
    state: &StoredState,
    has_files: bool,
    now_unix: u64,
    tls_rejected: bool,
) -> bool {
    if state.consent != Consent::Allowed || (!has_files && state.certificate_removed) {
        return false;
    }
    !has_files || tls_rejected || check_interval_elapsed(state, now_unix)
}

#[must_use]
pub fn should_download_release(
    state: &StoredState,
    has_files: bool,
    release: &GearheadRelease,
    now_unix: u64,
    tls_rejected: bool,
) -> bool {
    if state.consent != Consent::Allowed {
        return false;
    }
    if !has_files {
        return true;
    }
    let release_is_newer = state
        .extracted_version_code
        .is_none_or(|extracted| release.version_code() > extracted);
    let release_differs = state.extracted_version_code != Some(release.version_code());
    release_is_newer
        || (release_differs && (tls_rejected || identity_needs_renewal(state, now_unix)))
}

fn identity_needs_renewal(state: &StoredState, now_unix: u64) -> bool {
    state
        .certificate_not_after_unix
        .is_none_or(|not_after| now_unix.saturating_add(EXPIRY_RENEWAL_LEAD_SECS) >= not_after)
}

fn check_interval_elapsed(state: &StoredState, now_unix: u64) -> bool {
    state.last_checked_unix.is_none_or(|last_checked| {
        now_unix
            .checked_sub(last_checked)
            .is_none_or(|elapsed| elapsed >= UPDATE_CHECK_INTERVAL_SECS)
    })
}

#[cfg(test)]
mod tests;
