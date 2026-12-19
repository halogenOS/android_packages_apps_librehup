// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::fs;
use std::io;
use std::num::TryFromIntError;
use std::path::{Path, PathBuf};
use std::thread::{self, JoinHandle};
use std::time::{SystemTime, SystemTimeError, UNIX_EPOCH};

use jni::objects::{JByteArray, JObject, JString};
use jni::signature::MethodSignature;
use jni::strings::JNIStr;
use jni::{Env, JValue, JValueOwned, jni_sig, jni_str};
use librehup_aap_identity::{
    CertificateFailure, GEARHEAD_SIGNER_SHA256, IdentityStore, MAX_METADATA_BYTES, METADATA_URL,
    StoreError,
};
use librehup_aosp_host::{
    ApplicationError, catch_java_exception, load_app_class, log_warning, with_application,
};

use crate::certificate_update::{
    CertificateSource, Compression, DownloadLimits, Generation, GuardedStore, IdentityPresence,
    InstalledOutcome, RepositoryOutcome, SharedIdentityStore, SourceError, TransferFailure,
    UpdateReport, UpdateRequest, run_update,
};
use crate::inbox::Inbox;
use crate::storage::{StorageError, files_directory};
use crate::vehicle_certificate::{
    CheckReason, RunScope, UpdateRuns, VehicleCertificateStatus, VehicleVerdict,
    wants_installed_package,
};
use crate::worker::{VehicleCertificateMessage, WorkerMessage};
use repository_call::{RepositoryCallError, call_repository};

mod repository_call;

const IDENTITY_DIRECTORY: &str = "aap-identity";
const BRIDGE_CLASS: &JNIStr = jni_str!("org.halogenos.librehup.AapIdentityBridge");

pub(crate) type CertificateUpdateReport = UpdateReport<BridgeError>;

fn identity_directory() -> Result<PathBuf, StorageError> {
    files_directory().map(|directory| directory.join(IDENTITY_DIRECTORY))
}

#[derive(Default)]
pub(crate) struct VehicleCertificateKeeper {
    store: Option<SharedIdentityStore>,
    runs: UpdateRuns,
    vehicle: VehicleVerdict,
    run: Option<RunningUpdate>,
}

struct RunningUpdate {
    generation: Generation,
    thread: JoinHandle<()>,
}

#[must_use]
pub(crate) struct CertificateChange {
    pub(crate) status: VehicleCertificateStatus,
    pub(crate) identity_replaced: bool,
}

impl VehicleCertificateKeeper {
    pub(crate) fn shared_store(&mut self) -> Result<SharedIdentityStore, CertificateKeeperError> {
        if let Some(store) = &self.store {
            return Ok(store.clone());
        }
        let directory = identity_directory().map_err(CertificateKeeperError::Locate)?;
        let store = IdentityStore::new(directory).map_err(CertificateKeeperError::Open)?;
        let shared = SharedIdentityStore::new(store);
        self.store = Some(shared.clone());
        Ok(shared)
    }

    pub(crate) fn launched(&mut self, messages: &Inbox<WorkerMessage>) -> CertificateChange {
        self.request(CheckReason::Due, messages);
        self.kept()
    }

    pub(crate) fn resumed(&mut self, messages: &Inbox<WorkerMessage>) -> CertificateChange {
        self.request(CheckReason::Due, messages);
        self.kept()
    }

    pub(crate) fn allow(&mut self, messages: &Inbox<WorkerMessage>) -> CertificateChange {
        let allowed = self.allow_in_store();
        if allowed {
            self.request(CheckReason::AskedByPerson, messages);
        } else {
            self.runs.failed_to_start(CertificateFailure::LocalStorage);
        }
        self.kept()
    }

    pub(crate) fn revoke_consent(&mut self) -> CertificateChange {
        let declined = self.open_store().is_some_and(|store| {
            store
                .with(GuardedStore::decline)
                .inspect_err(|error| {
                    log_warning(
                        "cannot store the declined consent to the vehicle certificate download",
                        error,
                    );
                })
                .is_ok()
        });
        self.runs.withdrawn();
        if !declined {
            self.runs.failed_to_start(CertificateFailure::LocalStorage);
        }
        self.kept()
    }

    pub(crate) fn check(&mut self, messages: &Inbox<WorkerMessage>) -> CertificateChange {
        self.request(CheckReason::AskedByPerson, messages);
        self.kept()
    }

    pub(crate) fn remove(&mut self) -> CertificateChange {
        self.runs.withdrawn();
        let Some(store) = self.open_store() else {
            self.runs.failed_to_start(CertificateFailure::LocalStorage);
            return self.kept();
        };
        if let Err(error) = store.with(GuardedStore::remove_certificate) {
            log_warning("cannot remove the stored vehicle certificate", &error);
            self.runs.failed_to_start(CertificateFailure::LocalStorage);
        }
        CertificateChange {
            status: self.status(),
            identity_replaced: true,
        }
    }

    pub(crate) fn rejected_by_vehicle(
        &mut self,
        messages: &Inbox<WorkerMessage>,
    ) -> CertificateChange {
        self.vehicle.rejected();
        self.request(CheckReason::Due, messages);
        self.kept()
    }

    pub(crate) fn accepted_by_vehicle(&mut self) -> Option<CertificateChange> {
        self.vehicle.accepted().then(|| self.kept())
    }

    pub(crate) fn run_ended(
        &mut self,
        report: Option<&CertificateUpdateReport>,
        messages: &Inbox<WorkerMessage>,
    ) -> CertificateChange {
        let ended = self.run.take();
        let current = ended
            .as_ref()
            .is_some_and(|run| self.is_current(run.generation));
        if let Some(run) = ended
            && run.thread.join().is_err()
        {
            log_warning(
                "the update of the vehicle certificate stopped",
                &CertificateKeeperError::RunStopped,
            );
        }
        let (failure, identity_replaced) = match report {
            Some(report) => {
                log_failures(report);
                let failure = match &report.repository {
                    RepositoryOutcome::Failed(error) if current => Some(error.failure()),
                    RepositoryOutcome::Failed(_)
                    | RepositoryOutcome::NotWanted
                    | RepositoryOutcome::Current
                    | RepositoryOutcome::Replaced
                    | RepositoryOutcome::Superseded => None,
                };
                (failure, report.replaced_identity())
            }
            None => (current.then_some(CertificateFailure::Internal), false),
        };
        if identity_replaced {
            self.vehicle.replaced();
        }
        if let Some(queued) = self.runs.finished(failure) {
            self.request(queued, messages);
        }
        CertificateChange {
            status: self.status(),
            identity_replaced,
        }
    }

    pub(crate) fn status(&mut self) -> VehicleCertificateStatus {
        let Some(store) = self.open_store() else {
            return VehicleCertificateStatus::unreadable_storage(self.vehicle.is_rejected());
        };
        let read = store.with(|guarded| {
            let state = guarded.read_state()?;
            let presence = guarded.identity_presence()?;
            Ok::<_, StoreError>((state, presence))
        });
        match read {
            Ok((state, presence)) => {
                if let IdentityPresence::Corrupt(error) = &presence {
                    log_warning("the stored vehicle certificate is unusable", error);
                }
                self.runs
                    .status(&state, presence.is_valid(), self.vehicle.is_rejected())
            }
            Err(error) => {
                log_warning("cannot read the stored vehicle certificate state", &error);
                VehicleCertificateStatus::unreadable_storage(self.vehicle.is_rejected())
            }
        }
    }

    fn kept(&mut self) -> CertificateChange {
        CertificateChange {
            status: self.status(),
            identity_replaced: false,
        }
    }

    fn is_current(&self, generation: Generation) -> bool {
        self.store
            .as_ref()
            .is_some_and(|store| store.with(|guarded| guarded.generation()) == generation)
    }

    fn open_store(&mut self) -> Option<SharedIdentityStore> {
        self.shared_store()
            .inspect_err(|error| log_warning("cannot open the stored vehicle certificate", error))
            .ok()
    }

    fn allow_in_store(&mut self) -> bool {
        let Some(store) = self.open_store() else {
            return false;
        };
        match store.with(GuardedStore::allow) {
            Ok(()) => true,
            Err(error) => {
                log_warning(
                    "cannot store the consent to the vehicle certificate download",
                    &error,
                );
                false
            }
        }
    }

    fn request(&mut self, reason: CheckReason, messages: &Inbox<WorkerMessage>) {
        let Some(store) = self.open_store() else {
            self.not_started(reason, CertificateFailure::LocalStorage);
            return;
        };
        let now_unix = match now_unix() {
            Ok(now_unix) => now_unix,
            Err(error) => {
                log_warning(
                    "cannot read the time to check the vehicle certificate",
                    &error,
                );
                self.not_started(reason, CertificateFailure::Internal);
                return;
            }
        };
        let planned = store.with(|guarded| {
            let state = guarded.read_state()?;
            let presence = guarded.identity_presence()?;
            let has_identity = presence.is_valid();
            let repository =
                reason.wants_repository(&state, has_identity, now_unix, self.vehicle.is_rejected());
            let installed = wants_installed_package(&state, has_identity);
            Ok::<_, StoreError>((presence, repository, installed, guarded.generation()))
        });
        let (scope, generation) = match planned {
            Ok((presence, repository, installed, generation)) => {
                if let IdentityPresence::Corrupt(error) = &presence {
                    log_warning("the stored vehicle certificate is unusable", error);
                }
                if repository {
                    (RunScope::Repository, generation)
                } else if installed {
                    (RunScope::InstalledPackageOnly, generation)
                } else {
                    return;
                }
            }
            Err(error) => {
                log_warning("cannot read the stored vehicle certificate state", &error);
                self.not_started(reason, CertificateFailure::LocalStorage);
                return;
            }
        };
        if !self.runs.start_or_queue(reason) {
            return;
        }
        let update = UpdateRequest {
            generation,
            reason,
            rejected_by_vehicle: self.vehicle.is_rejected(),
            now_unix,
        };
        let messages = messages.clone();
        let spawned = thread::Builder::new()
            .name("vehicle-certificate".to_owned())
            .spawn(move || {
                let mut notice = RunEndNotice {
                    messages,
                    report: None,
                };
                notice.report = Some(Box::new(run_update(
                    &store,
                    &AospCertificateSource,
                    &update,
                )));
            });
        match spawned {
            Ok(thread) => {
                self.runs.started(scope);
                self.run = Some(RunningUpdate { generation, thread });
            }
            Err(error) => {
                log_warning(
                    "cannot start the update of the vehicle certificate",
                    &CertificateKeeperError::Start(error),
                );
                if scope == RunScope::Repository {
                    self.runs.failed_to_start(CertificateFailure::Internal);
                }
            }
        }
    }
}

impl VehicleCertificateKeeper {
    const fn not_started(&mut self, reason: CheckReason, cause: CertificateFailure) {
        match reason {
            CheckReason::AskedByPerson => self.runs.failed_to_start(cause),
            CheckReason::Due => {}
        }
    }
}

fn log_failures(report: &CertificateUpdateReport) {
    if let InstalledOutcome::Failed(error) = &report.installed {
        log_warning(
            "cannot take the vehicle certificate from the installed projection app",
            error,
        );
    }
    if let RepositoryOutcome::Failed(error) = &report.repository {
        log_warning(
            "cannot update the vehicle certificate; any stored certificate is kept",
            error,
        );
    }
}

fn now_unix() -> Result<u64, SystemTimeError> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
}

struct RunEndNotice {
    messages: Inbox<WorkerMessage>,
    report: Option<Box<CertificateUpdateReport>>,
}

impl Drop for RunEndNotice {
    fn drop(&mut self) {
        self.messages.post(WorkerMessage::VehicleCertificate(
            VehicleCertificateMessage::RunEnded(self.report.take()),
        ));
    }
}

struct AospCertificateSource;

impl CertificateSource for AospCertificateSource {
    type Error = BridgeError;
    type Download = TempApkFile;

    fn installed_package(&self) -> Result<Option<PathBuf>, Self::Error> {
        with_application(|env, context| {
            let signer = env.new_string(GEARHEAD_SIGNER_SHA256)?;
            let path = call_bridge(
                env,
                jni_str!("installedGearheadSourcePath"),
                &jni_sig!("(Landroid/content/Context;Ljava/lang/String;)Ljava/lang/String;"),
                &[JValue::Object(context), JValue::Object(&signer)],
            )?
            .l()?;
            optional_string(env, path)
        })
        .map(|path| path.map(PathBuf::from))
        .map_err(BridgeError::Call)
    }

    fn fetch_metadata(&self) -> Result<Vec<u8>, Self::Error> {
        let max_bytes = i32::try_from(MAX_METADATA_BYTES).map_err(BridgeError::Limit)?;
        with_application(|env, _context| {
            let url = env.new_string(METADATA_URL)?;
            let body = call_repository(
                env,
                jni_str!("fetchMetadata"),
                &jni_sig!("(Ljava/lang/String;I)[B"),
                &[JValue::Object(&url), JValue::Int(max_bytes)],
            )?
            .l()?;
            let body = env.cast_local::<JByteArray>(body)?;
            Ok(env.convert_byte_array(&body)?)
        })
        .map_err(BridgeError::Repository)
    }

    fn download(
        &self,
        url: &str,
        compression: Compression,
        limits: DownloadLimits,
    ) -> Result<Self::Download, Self::Error> {
        let max_wire_bytes = i64::try_from(limits.wire).map_err(BridgeError::Limit)?;
        let max_output_bytes = i64::try_from(limits.output).map_err(BridgeError::Limit)?;
        let gzipped = match compression {
            Compression::Gzip => true,
            Compression::Plain => false,
        };
        let path = with_application(|env, context| {
            let url = env.new_string(url)?;
            let path = call_repository(
                env,
                jni_str!("downloadApkToTemp"),
                &jni_sig!("(Landroid/content/Context;Ljava/lang/String;ZJJ)Ljava/lang/String;"),
                &[
                    JValue::Object(context),
                    JValue::Object(&url),
                    JValue::Bool(gzipped),
                    JValue::Long(max_wire_bytes),
                    JValue::Long(max_output_bytes),
                ],
            )?
            .l()?;
            Ok(optional_string(env, path)?)
        })
        .map_err(BridgeError::Repository)?;
        path.map(|path| TempApkFile(PathBuf::from(path)))
            .ok_or(BridgeError::NoDownload)
    }

    fn is_signed_by_projection_signer(&self, apk: &Path) -> Result<bool, Self::Error> {
        let apk = apk.to_str().ok_or(BridgeError::UnreadablePath)?;
        with_application(|env, context| {
            let apk = env.new_string(apk)?;
            let signer = env.new_string(GEARHEAD_SIGNER_SHA256)?;
            call_bridge(
                env,
                jni_str!("verifyApkSigner"),
                &jni_sig!("(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;)Z"),
                &[
                    JValue::Object(context),
                    JValue::Object(&apk),
                    JValue::Object(&signer),
                ],
            )?
            .z()
        })
        .map_err(BridgeError::Call)
    }
}

fn call_bridge<'local>(
    env: &mut Env<'local>,
    method: &JNIStr,
    signature: &MethodSignature<'_, '_>,
    arguments: &[JValue<'_>],
) -> jni::errors::Result<JValueOwned<'local>> {
    let bridge = load_app_class(env, BRIDGE_CLASS)?;
    env.call_static_method(&bridge, method, signature, arguments)
        .map_err(|error| catch_java_exception(env, error))
}

fn optional_string(env: &mut Env<'_>, value: JObject<'_>) -> jni::errors::Result<Option<String>> {
    if value.is_null() {
        return Ok(None);
    }
    env.cast_local::<JString>(value)?
        .try_to_string(env)
        .map(Some)
}

pub(crate) struct TempApkFile(PathBuf);

impl AsRef<Path> for TempApkFile {
    fn as_ref(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempApkFile {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_file(&self.0)
            && error.kind() != io::ErrorKind::NotFound
        {
            log_warning("cannot delete the downloaded projection APK", &error);
        }
    }
}

#[derive(Debug)]
pub(crate) enum BridgeError {
    Call(ApplicationError<jni::errors::Error>),
    Repository(ApplicationError<RepositoryCallError>),
    Limit(TryFromIntError),
    NoDownload,
    UnreadablePath,
}

impl Display for BridgeError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Call(_) => "a call to the certificate bridge failed",
            Self::Repository(_) => {
                "a request of the certificate bridge to the app repository failed"
            }
            Self::Limit(_) => "a size limit does not fit the certificate bridge",
            Self::NoDownload => "the certificate bridge returned no downloaded file",
            Self::UnreadablePath => "the path of the downloaded APK is not UTF-8",
        })
    }
}

impl StdError for BridgeError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Call(error) => Some(error),
            Self::Repository(error) => Some(error),
            Self::Limit(error) => Some(error),
            Self::NoDownload | Self::UnreadablePath => None,
        }
    }
}

impl SourceError for BridgeError {
    fn transfer_failure(&self) -> Option<TransferFailure> {
        match self {
            Self::Repository(ApplicationError::Call(error)) => error.transfer_failure(),
            Self::Repository(ApplicationError::Unavailable)
            | Self::Call(_)
            | Self::Limit(_)
            | Self::NoDownload
            | Self::UnreadablePath => None,
        }
    }
}

#[derive(Debug)]
pub(crate) enum CertificateKeeperError {
    Locate(StorageError),
    Open(StoreError),
    Start(io::Error),
    RunStopped,
}

impl Display for CertificateKeeperError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Locate(_) => "cannot locate the directory of the vehicle certificate",
            Self::Open(_) => "cannot open the directory of the vehicle certificate",
            Self::Start(_) => "cannot start the thread of the update",
            Self::RunStopped => "the update thread panicked",
        })
    }
}

impl StdError for CertificateKeeperError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Locate(error) => Some(error),
            Self::Open(error) => Some(error),
            Self::Start(error) => Some(error),
            Self::RunStopped => None,
        }
    }
}
