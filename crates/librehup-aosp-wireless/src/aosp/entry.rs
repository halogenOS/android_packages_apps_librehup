// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeMap;
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::io;
use std::sync::mpsc::Receiver;
use std::thread::{self, JoinHandle};

use jni::objects::JObject;
use jni::{Env, EnvUnowned, JavaVM};
use librehup_aosp_host::{EntryError, Handler, PlatformCall, boundary, enter, worker_result};
use librehup_wireless_transport::{
    BluetoothAddress, PathEnd, PathNote, PathObserver, PathStopped, VehicleNetwork,
    WirelessConnection, WirelessStage,
};

use crate::aosp::platform::{JavaObject, PathCancellation, cancel_path, close_listen_servers_on};
use crate::aosp::{AospError, AospPlatform};
use crate::{PathKind, PathRun, StopMode, WifiHandover};

pub type PathOutcome = Result<WirelessConnection<AospPlatform>, PathEnd<AospError>>;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PathStart {
    Listen(BluetoothAddress),
    RememberedWifi(VehicleNetwork),
    Dial(BluetoothAddress),
}

impl PathStart {
    fn claimant(&self) -> Option<(PathKind, BluetoothAddress)> {
        match self {
            Self::Listen(vehicle) => Some((PathKind::Listen, vehicle.clone())),
            Self::Dial(vehicle) => Some((PathKind::Dial, vehicle.clone())),
            Self::RememberedWifi(_) => None,
        }
    }
}

pub enum PathReport {
    Stage(WirelessStage),
    Note(PathNote),
    Answered,
    Ended(Box<PathOutcome>),
    WorkerStopped,
}

type Reports = Box<dyn FnMut(PathReport) + Send>;

struct ReportingObserver<'a> {
    reports: &'a mut Reports,
    grant: &'a Receiver<()>,
    cancellation: &'a PathCancellation,
}

impl PathObserver for ReportingObserver<'_> {
    fn stage(&mut self, stage: WirelessStage) {
        (self.reports)(PathReport::Stage(stage));
    }

    fn note(&mut self, note: PathNote) {
        (self.reports)(PathReport::Note(note));
    }

    fn claim(&mut self) -> Result<(), PathStopped> {
        (self.reports)(PathReport::Answered);
        self.grant.recv().map_err(|_| PathStopped)
    }

    fn stopped(&self) -> bool {
        self.cancellation.stopped()
    }
}

fn run_path(
    platform: &mut AospPlatform,
    start: &PathStart,
    observer: &mut ReportingObserver<'_>,
) -> PathOutcome {
    match start {
        PathStart::Listen(vehicle) => {
            librehup_wireless_transport::listen(platform, vehicle, observer)
        }
        PathStart::RememberedWifi(network) => {
            librehup_wireless_transport::join_remembered(platform, network, observer)
        }
        PathStart::Dial(vehicle) => librehup_wireless_transport::dial(platform, vehicle, observer),
    }
}

struct Attach(AospPlatform);
struct StartPath {
    run: PathRun,
    start: PathStart,
    grant: Receiver<()>,
    reports: Reports,
}
struct StopLookup(PathRun);
struct TakePath(PathRun);
struct LookupHandover;
struct LookupVm;

#[derive(Default)]
struct Wireless {
    platform: Option<AospPlatform>,
    paths: BTreeMap<PathRun, RunningPath>,
}

struct RunningPath {
    worker: Option<JoinHandle<()>>,
    cancellation: PathCancellation,
    claimant: Option<(PathKind, BluetoothAddress)>,
}

impl RunningPath {
    fn join(&mut self) -> Result<(), WirelessError> {
        self.worker.take().map_or(Ok(()), |worker| {
            worker.join().map_err(|_| WirelessError::WorkerStopped)
        })
    }
}

impl Drop for RunningPath {
    fn drop(&mut self) {
        if self.worker.is_none() {
            return;
        }
        if let Err(error) = cancel_path(&self.cancellation) {
            librehup_aosp_host::log_warning("cannot release a dropped wireless path", &error);
        }
        if let Err(error) = self.join() {
            librehup_aosp_host::log_warning("a dropped wireless path stopped", &error);
        }
    }
}

impl PlatformCall for Attach {
    type Owner = Wireless;
}

impl PlatformCall for StartPath {
    type Owner = Wireless;
}

impl PlatformCall for StopLookup {
    type Owner = Wireless;
}

impl PlatformCall for TakePath {
    type Owner = Wireless;
}

impl PlatformCall for LookupHandover {
    type Owner = Wireless;
}

impl PlatformCall for LookupVm {
    type Owner = Wireless;
}

impl Handler<Attach> for Wireless {
    type Output = Option<AospPlatform>;
    type Error = WirelessError;

    fn handle(&mut self, call: Attach) -> Result<Self::Output, Self::Error> {
        Ok(self.platform.replace(call.0))
    }
}

impl Handler<StartPath> for Wireless {
    type Output = Option<WifiHandover<JavaObject>>;
    type Error = WirelessError;

    fn handle(&mut self, call: StartPath) -> Result<Self::Output, Self::Error> {
        if self.paths.contains_key(&call.run) {
            return Err(WirelessError::AlreadyRunning(call.run));
        }
        let platform = self.platform.as_ref().ok_or(WirelessError::NotAttached)?;
        let claimant = call.start.claimant();
        let handover = platform.wifi_handover();
        let (mut worker_platform, cancellation) = platform
            .for_path(call.run, claimant.clone())
            .map_err(WirelessError::Prepare)?;
        let StartPath {
            run,
            start,
            grant,
            mut reports,
        } = call;
        let path_cancellation = cancellation.clone();
        let worker = thread::Builder::new()
            .name(format!("wireless-path-{}", run.as_u64()))
            .spawn(move || {
                let outcome = worker_result(|| {
                    let mut observer = ReportingObserver {
                        reports: &mut reports,
                        grant: &grant,
                        cancellation: &path_cancellation,
                    };
                    run_path(&mut worker_platform, &start, &mut observer)
                });
                reports(match outcome {
                    Ok(outcome) => PathReport::Ended(Box::new(outcome)),
                    Err(_) => PathReport::WorkerStopped,
                });
            })
            .map_err(WirelessError::Start)?;
        let previous = self.paths.insert(
            run,
            RunningPath {
                worker: Some(worker),
                cancellation,
                claimant,
            },
        );
        drop(previous);
        Ok(Some(handover))
    }
}

struct StopTarget {
    cancellation: PathCancellation,
    claimant: Option<(PathKind, BluetoothAddress)>,
    handover: Option<WifiHandover<JavaObject>>,
}

impl Handler<StopLookup> for Wireless {
    type Output = StopTarget;
    type Error = WirelessError;

    fn handle(&mut self, call: StopLookup) -> Result<Self::Output, Self::Error> {
        let path = self
            .paths
            .get(&call.0)
            .ok_or(WirelessError::NotRunning(call.0))?;
        Ok(StopTarget {
            cancellation: path.cancellation.clone(),
            claimant: path.claimant.clone(),
            handover: self.platform.as_ref().map(AospPlatform::wifi_handover),
        })
    }
}

struct TakenPath {
    running: RunningPath,
    handover: Option<WifiHandover<JavaObject>>,
}

impl Handler<TakePath> for Wireless {
    type Output = TakenPath;
    type Error = WirelessError;

    fn handle(&mut self, call: TakePath) -> Result<Self::Output, Self::Error> {
        let running = self
            .paths
            .remove(&call.0)
            .ok_or(WirelessError::NotRunning(call.0))?;
        Ok(TakenPath {
            running,
            handover: self.platform.as_ref().map(AospPlatform::wifi_handover),
        })
    }
}

impl Handler<LookupHandover> for Wireless {
    type Output = Option<WifiHandover<JavaObject>>;
    type Error = WirelessError;

    fn handle(&mut self, _call: LookupHandover) -> Result<Self::Output, Self::Error> {
        Ok(self.platform.as_ref().map(AospPlatform::wifi_handover))
    }
}

impl Handler<LookupVm> for Wireless {
    type Output = Option<JavaVM>;
    type Error = WirelessError;

    fn handle(&mut self, _call: LookupVm) -> Result<Self::Output, Self::Error> {
        Ok(self.platform.as_ref().map(AospPlatform::java_vm))
    }
}

/// # Errors
/// Returns attachment, worker-startup or process-actor failures.
pub fn start_path(
    run: PathRun,
    start: PathStart,
    grant: Receiver<()>,
    reports: impl FnMut(PathReport) + Send + 'static,
) -> Result<(), EntryError<WirelessError>> {
    let vehicle = start.claimant().map(|(_, vehicle)| vehicle);
    let handover = enter(StartPath {
        run,
        start,
        grant,
        reports: Box::new(reports),
    })?;
    if let (Some(handover), Some(vehicle)) = (handover, vehicle)
        && let Err(error) = handover.release_for_other_vehicle(&vehicle)
    {
        librehup_aosp_host::log_warning("cannot release previous vehicle Wi-Fi handover", &error);
    }
    Ok(())
}

/// # Errors
/// Returns an unknown path, process-actor or release failures.
pub fn stop_path(run: PathRun, mode: StopMode) -> Result<(), EntryError<WirelessError>> {
    let target = enter(StopLookup(run))?;
    if let Some(handover) = target.handover {
        let result = match mode {
            StopMode::HandoverWifi { claimant, vehicle } => handover.park(run, claimant, vehicle),
            StopMode::Normal => match target.claimant {
                Some((kind, vehicle)) => handover.release_claimed(kind, &vehicle),
                None => Ok(()),
            },
        };
        if let Err(error) = result {
            librehup_aosp_host::log_warning("cannot update Wi-Fi request handover", &error);
        }
    }
    cancel_path(&target.cancellation)
        .map_err(|error| EntryError::Process(WirelessError::Cancel(error)))
}

/// # Errors
/// Returns process-actor failures.
pub fn clear_wifi_handover() -> Result<(), EntryError<WirelessError>> {
    if let Some(handover) = enter(LookupHandover)?
        && let Err(error) = handover.clear()
    {
        librehup_aosp_host::log_warning("cannot clear Wi-Fi request handover", &error);
    }
    Ok(())
}

/// # Errors
/// Returns process-actor or JNI release failures.
pub fn close_listen_servers() -> Result<(), EntryError<WirelessError>> {
    if let Some(vm) = enter(LookupVm)? {
        close_listen_servers_on(&vm)
            .map_err(|error| EntryError::Process(WirelessError::CloseListenServers(error)))?;
    }
    Ok(())
}

/// # Errors
/// Returns an unknown path, process-actor or worker failures.
pub fn finish_path(run: PathRun) -> Result<(), EntryError<WirelessError>> {
    let TakenPath {
        mut running,
        handover,
    } = enter(TakePath(run))?;
    if let Some(handover) = handover
        && let Err(error) = handover.path_finished(
            run,
            running
                .claimant
                .as_ref()
                .map(|(kind, vehicle)| (*kind, vehicle)),
        )
    {
        librehup_aosp_host::log_warning("cannot release finished path Wi-Fi handover", &error);
    }
    running.join().map_err(EntryError::Process)
}

#[derive(Debug)]
pub enum WirelessError {
    NotAttached,
    AlreadyRunning(PathRun),
    NotRunning(PathRun),
    Prepare(jni::errors::Error),
    Start(io::Error),
    WorkerStopped,
    Cancel(AospError),
    CloseListenServers(AospError),
}

impl Display for WirelessError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotAttached => formatter.write_str("the application is not attached"),
            Self::AlreadyRunning(run) => {
                write!(formatter, "wireless path {} already runs", run.as_u64())
            }
            Self::NotRunning(run) => {
                write!(formatter, "wireless path {} does not run", run.as_u64())
            }
            Self::Prepare(_) => formatter.write_str("cannot prepare the wireless path"),
            Self::Start(_) => formatter.write_str("cannot start the wireless path worker"),
            Self::WorkerStopped => {
                formatter.write_str("the wireless path worker stopped without a result")
            }
            Self::Cancel(_) => formatter.write_str("cannot stop the wireless path"),
            Self::CloseListenServers(_) => {
                formatter.write_str("cannot close the Bluetooth listen servers")
            }
        }
    }
}

impl StdError for WirelessError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Prepare(error) => Some(error),
            Self::Start(error) => Some(error),
            Self::Cancel(error) | Self::CloseListenServers(error) => Some(error),
            Self::NotAttached
            | Self::AlreadyRunning(_)
            | Self::NotRunning(_)
            | Self::WorkerStopped => None,
        }
    }
}

// SAFETY: This uniquely exports NativeEntry.wirelessHostCreated with the JNI
// (JNIEnv, jobject, Context) -> void signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_wirelessHostCreated")]
pub extern "system" fn attach(mut env: EnvUnowned<'_>, _: JObject<'_>, context: JObject<'_>) {
    boundary(&mut env, |env: &mut Env<'_>| {
        let platform = AospPlatform::new(env, &context)?;
        let previous = enter(Attach(platform))?;
        drop(previous);
        Ok(())
    });
}
