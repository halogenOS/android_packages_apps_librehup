// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::mpsc::{self, Sender};
use std::time::Duration;

use librehup_aap_control::ShutdownReason;
use librehup_aap_driver::{Outcome, SessionEnd};
use librehup_aosp_host::{clock::boot_time_now, log_warning};
use librehup_aosp_permissions::Permission;
use librehup_aosp_wireless::{
    AospPlatform, AudioProfile, PathKind as WirelessPathKind, PathOutcome, PathReport, PathRun,
    PathStart, ProfileState, StopMode as WirelessStopMode, VehicleSignal,
};
use librehup_projection_api::SessionId;
use librehup_usb_transport::UsbCable;
use librehup_vehicle_memory::{BluetoothAddress, PairedVehicle, RememberedVehicle, TripEvent};
use librehup_wireless_transport::{
    ConnectError, ConnectionStage, FailureReason, PathEnd, PathNote, SetupStatus,
    WirelessConnection,
};
use librehup_wireless_wait::{
    AudioProfile as WaitAudioProfile, Link, PathResult, ProjectionEnd, StopMode, WaitAction,
    WaitInput, WaitRefusal, WirelessPath,
};

use super::{Worker, WorkerMessage};
use crate::coordinator::{Platform, WaitStartError, WirelessSession};
use crate::remembered_vehicle_file::RememberedVehicleFile;
use crate::session;
use crate::vehicle_services::DriveError;
use crate::vehicle_wait_state::{BootInstant, VehicleWaitState};
use crate::wait_log::WaitNote;
use crate::{CompositionError, Event, WaitFailure};

#[derive(Default)]
pub(super) struct VehicleWaitHost {
    memory: Memory,
    saved: Option<RememberedVehicle>,
    state: VehicleWaitState,
    paths: BTreeMap<WirelessPath, HostedPath>,
    connection: Option<WirelessConnection<AospPlatform>>,
    session: Option<SessionId>,
    last_run: u64,
    published_vehicle: Option<PairedVehicle>,
}

#[derive(Default)]
enum Memory {
    #[default]
    Unread,
    Stored(RememberedVehicleFile),
    Unavailable,
}

struct HostedPath {
    run: PathRun,
    grant: Option<Sender<()>>,
}

impl VehicleWaitHost {
    fn next_run(&mut self) -> Option<PathRun> {
        self.last_run = self.last_run.checked_add(1)?;
        Some(PathRun::new(self.last_run))
    }

    pub(super) fn reset_published_vehicle(&mut self) {
        self.published_vehicle = None;
    }
}

impl Worker {
    pub(super) fn vehicle_signal(&mut self, signal: VehicleSignal) {
        WaitNote::Sighting(&signal).write();
        let input = match signal {
            VehicleSignal::LinkUp(vehicle) => {
                self.vehicle_wait
                    .state
                    .record_link(vehicle.clone(), Link::Up, boot_now());
                WaitInput::Link {
                    vehicle,
                    link: Link::Up,
                }
            }
            VehicleSignal::LinkDown(vehicle) => {
                self.vehicle_wait
                    .state
                    .record_link_down(&vehicle, boot_now());
                WaitInput::Link {
                    vehicle,
                    link: Link::Down,
                }
            }
            VehicleSignal::LinkEncrypted(vehicle) => {
                self.vehicle_wait
                    .state
                    .record_link(vehicle.clone(), Link::Working, boot_now());
                WaitInput::Link {
                    vehicle,
                    link: Link::Working,
                }
            }
            VehicleSignal::AudioProfile {
                vehicle,
                profile,
                state,
            } => return self.audio_profile_changed(vehicle, profile, state),
            VehicleSignal::AudioProfilePresent { vehicle, profile } => {
                return self.audio_profile_present(vehicle, profile);
            }
            VehicleSignal::BondsChanged => return self.emit(Event::BondsChanged),
            VehicleSignal::BluetoothOn => {
                self.vehicle_wait.state.record_bluetooth_on();
                WaitInput::BluetoothOn
            }
            VehicleSignal::BluetoothOff => {
                self.vehicle_wait.state.record_bluetooth_off();
                WaitInput::BluetoothOff
            }
            VehicleSignal::WifiOn => {
                self.vehicle_wait.state.record_wifi_on();
                WaitInput::WifiOn
            }
            VehicleSignal::WifiOff => {
                self.vehicle_wait.state.record_wifi_off();
                WaitInput::WifiOff
            }
        };
        self.drive_wait(input);
    }

    fn audio_profile_changed(
        &mut self,
        vehicle: BluetoothAddress,
        profile: AudioProfile,
        state: ProfileState,
    ) {
        self.load_wait();
        self.record_audio_profile(&vehicle, profile, state);
        match state {
            ProfileState::Connected => {
                self.drive_wait(WaitInput::AudioProfileConnected {
                    vehicle,
                    profile: wait_audio_profile(profile),
                });
            }
            ProfileState::Disconnected => {
                self.drive_wait(WaitInput::AudioProfileDisconnected {
                    vehicle,
                    profile: wait_audio_profile(profile),
                });
            }
            ProfileState::Connecting | ProfileState::Disconnecting => {}
        }
    }

    fn audio_profile_present(&mut self, vehicle: BluetoothAddress, profile: AudioProfile) {
        self.load_wait();
        self.record_audio_profile(&vehicle, profile, ProfileState::Connected);
        self.drive_wait(WaitInput::AudioProfilePresent {
            vehicle,
            profile: wait_audio_profile(profile),
        });
    }

    fn record_audio_profile(
        &mut self,
        vehicle: &BluetoothAddress,
        profile: AudioProfile,
        state: ProfileState,
    ) {
        let audio = self
            .vehicle_wait
            .state
            .record_audio(vehicle, profile, state, boot_now());
        self.drive_wait(WaitInput::Audio {
            vehicle: vehicle.clone(),
            audio,
        });
    }

    pub(super) fn usb_cable(&mut self, cable: UsbCable) {
        WaitNote::Cable(cable).write();
        self.usb_guard_cable_changed(cable);
        self.vehicle_wait.state.set_usb(cable);
        self.emit(Event::UsbCable(cable));
        self.drive_wait(WaitInput::Usb(cable));
    }

    pub(super) fn connect_tapped(&mut self, vehicle: PairedVehicle) {
        self.load_wait();
        let input = self.vehicle_wait.state.prepare_connect_tap(vehicle);
        self.drive_wait(input);
    }

    pub(super) fn make_way_for_stream(&mut self) {
        if self.coordinator.is_waiting() || !self.vehicle_wait.paths.is_empty() {
            self.drive_wait(WaitInput::Refused(WaitRefusal::AnotherConnectionActive));
        }
    }

    pub(super) fn wireless_session_finished(&mut self, id: SessionId, end: ProjectionEnd) {
        if self.vehicle_wait.session != Some(id) {
            return;
        }
        self.vehicle_wait.session = None;
        self.drive_wait(WaitInput::ProjectionEnded(end));
    }

    pub(super) fn path_reported(&mut self, path: WirelessPath, run: PathRun, report: PathReport) {
        let current = self.vehicle_wait.paths.get(&path).map(|hosted| hosted.run) == Some(run);
        match report {
            PathReport::Ended(outcome) => {
                self.finish_wait_path(path, run, current);
                if current {
                    let result = self.path_result(path, *outcome);
                    self.drive_wait(WaitInput::PathEnded { path, result });
                    self.vehicle_wait.connection = None;
                }
            }
            PathReport::WorkerStopped => {
                self.finish_wait_path(path, run, current);
                self.emit(Event::WaitFailed(WaitFailure::PathWorkerStopped));
                if current {
                    self.drive_wait(failed(path));
                }
            }
            PathReport::Stage(_) | PathReport::Note(_) | PathReport::Answered if !current => {}
            PathReport::Stage(stage) => {
                WaitNote::Stage { path, stage }.write();
                self.drive_wait(WaitInput::Stage { path, stage });
            }
            PathReport::Note(note) => {
                WaitNote::Progress { path, note }.write();
                if matches!(
                    note,
                    PathNote::BootstrapMessage { .. } | PathNote::StartResponse(_)
                ) {
                    self.drive_wait(WaitInput::BootstrapHeard(path));
                }
                if let PathNote::StartResponse(status) = note {
                    if status == SetupStatus::WifiNotStarted {
                        self.drive_wait(WaitInput::WifiStartRefused(path));
                    } else {
                        self.drive_wait(WaitInput::WifiStartAnswered(path));
                    }
                }
            }
            PathReport::Answered => {
                WaitNote::Answered(path).write();
                self.drive_wait(WaitInput::Answered(path));
            }
        }
    }

    fn finish_wait_path(&mut self, path: WirelessPath, run: PathRun, current: bool) {
        if current && let Some(finished) = self.vehicle_wait.paths.remove(&path) {
            drop(finished.grant);
        }
        if let Err(error) = librehup_aosp_wireless::finish_path(run) {
            self.emit(Event::WaitFailed(WaitFailure::FinishPath(error)));
        }
    }

    fn path_result(&mut self, path: WirelessPath, outcome: PathOutcome) -> PathResult {
        match outcome {
            Ok(connection) => {
                let network = connection.vehicle_network().clone();
                self.vehicle_wait.connection = Some(connection);
                PathResult::Connected(network)
            }
            Err(PathEnd::Stopped) => {
                WaitNote::Ended(path).write();
                PathResult::Stopped
            }
            Err(PathEnd::Failed(error)) => {
                let reason = error.reason();
                WaitNote::Failed {
                    path,
                    reason,
                    error: &error,
                }
                .write();
                if matches!(
                    &error,
                    ConnectError::Stage {
                        stage: ConnectionStage::Projection(platform),
                        ..
                    } if platform.is_projection_refused()
                ) {
                    PathResult::ProjectionRefused
                } else {
                    PathResult::Failed(reason)
                }
            }
        }
    }

    pub(super) fn drive_wait(&mut self, input: WaitInput) {
        self.load_wait();
        let mut inputs = VecDeque::from([input]);
        while let Some(input) = inputs.pop_front() {
            let Some(wait) = self.vehicle_wait.state.wait_mut() else {
                self.publish_live_status();
                return;
            };
            let actions = wait.apply(input);
            let vehicle = wait.memory().vehicle().clone();
            for action in actions {
                self.run_wait_action(&vehicle, action, &mut inputs);
            }
        }
        self.save_memory();
        self.publish_remembered_vehicle();
        self.publish_wait();
        self.publish_live_status();
    }

    fn run_wait_action(
        &mut self,
        vehicle: &PairedVehicle,
        action: WaitAction,
        inputs: &mut VecDeque<WaitInput>,
    ) {
        match action {
            WaitAction::Start(path) => self.start_wait_path(vehicle, path, inputs),
            WaitAction::Stop { path, mode } => self.stop_wait_path(path, mode, inputs),
            WaitAction::CloseListenServer => {
                if let Err(error) = librehup_aosp_wireless::close_listen_servers() {
                    self.emit(Event::WaitFailed(WaitFailure::CloseListenServers(error)));
                }
            }
            WaitAction::Grant(path) => {
                if !self.ensure_wait_started(vehicle, inputs) {
                    return;
                }
                WaitNote::Granted(path).write();
                if let Some(grant) = self
                    .vehicle_wait
                    .paths
                    .get(&path)
                    .and_then(|hosted| hosted.grant.as_ref())
                    && grant.send(()).is_err()
                {
                    WaitNote::GrantUnheard(path).write();
                }
            }
            WaitAction::Held { path, hold } => WaitNote::Held { path, hold }.write(),
            WaitAction::Remember(event) => {
                if event == TripEvent::StoppedByUser {
                    self.vehicle_wait.state.record_stopped_at(boot_now());
                } else if self
                    .vehicle_wait
                    .state
                    .wait()
                    .is_none_or(|wait| !wait.memory().trip().stopped_by_user())
                {
                    self.vehicle_wait.state.record_stopped_at(None);
                }
                if let Some(wait) = self.vehicle_wait.state.wait() {
                    let trip = wait.memory().trip();
                    WaitNote::Remembered { event, trip }.write();
                }
            }
            WaitAction::Connected(path) => self.project_wirelessly(vehicle, path, inputs),
            WaitAction::End(end) => {
                WaitNote::WaitEnded(end).write();
                self.disarm_safe_mode();
                if let Err(error) = librehup_aosp_wireless::clear_wifi_handover() {
                    self.emit(Event::WaitFailed(WaitFailure::StopPath(error)));
                }
                if let Err(error) = self.coordinator.wait_ended(&mut self.platform) {
                    self.emit(Event::CompositionFailed(error));
                }
                self.emit(Event::WaitEnded {
                    vehicle: vehicle.clone(),
                    end,
                });
            }
        }
    }

    fn ensure_wait_started(
        &mut self,
        vehicle: &PairedVehicle,
        inputs: &mut VecDeque<WaitInput>,
    ) -> bool {
        if let Err(error) = self
            .coordinator
            .start_wait(&vehicle.address, &mut self.platform)
        {
            let refusal = match error {
                WaitStartError::OperationActive => WaitRefusal::AnotherConnectionActive,
                WaitStartError::MissingPermissions => WaitRefusal::NearbyDevicesNotAllowed,
                WaitStartError::BackgroundStartRefused(error) => {
                    WaitNote::BackgroundStartRefused(&error).write();
                    WaitRefusal::BackgroundStartNotAllowed
                }
                WaitStartError::Platform(error) => {
                    self.emit(Event::CompositionFailed(error));
                    WaitRefusal::ServiceNotStarted
                }
            };
            inputs.push_back(WaitInput::Refused(refusal));
            return false;
        }
        true
    }

    fn start_wait_path(
        &mut self,
        vehicle: &PairedVehicle,
        path: WirelessPath,
        inputs: &mut VecDeque<WaitInput>,
    ) {
        if inputs
            .iter()
            .any(|input| matches!(input, WaitInput::Refused(_)))
        {
            return;
        }
        if path == WirelessPath::Listen {
            match self
                .platform
                .missing_grants(&BTreeSet::from(Permission::NEARBY_DEVICES))
            {
                Ok(missing) if missing.is_empty() => {}
                Ok(_) => {
                    inputs.push_back(WaitInput::Refused(WaitRefusal::NearbyDevicesNotAllowed));
                    return;
                }
                Err(error) => {
                    self.emit(Event::CompositionFailed(error));
                    inputs.push_back(WaitInput::Refused(WaitRefusal::ServiceNotStarted));
                    return;
                }
            }
        } else if !self.ensure_wait_started(vehicle, inputs) {
            return;
        }
        let start = self
            .vehicle_wait
            .state
            .wait()
            .and_then(|wait| path_start(path, wait.memory()));
        let Some(start) = start else {
            inputs.push_back(stopped(path));
            return;
        };
        let Some(run) = self.vehicle_wait.next_run() else {
            self.emit(Event::WaitFailed(WaitFailure::PathRunsExhausted));
            inputs.push_back(failed(path));
            return;
        };
        let (grant, granted) = mpsc::channel();
        let messages = self.messages.clone();
        let started = librehup_aosp_wireless::start_path(run, start, granted, move |report| {
            messages.post(WorkerMessage::PathReport { path, run, report });
        });
        match started {
            Ok(()) => {
                WaitNote::Started(path).write();
                let hosted = HostedPath {
                    run,
                    grant: Some(grant),
                };
                if let Some(earlier) = self.vehicle_wait.paths.insert(path, hosted)
                    && let Err(error) =
                        librehup_aosp_wireless::stop_path(earlier.run, WirelessStopMode::Normal)
                {
                    self.emit(Event::WaitFailed(WaitFailure::StopPath(error)));
                }
            }
            Err(error) => {
                self.emit(Event::WaitFailed(WaitFailure::StartPath(error)));
                inputs.push_back(failed(path));
            }
        }
    }

    fn stop_wait_path(
        &mut self,
        path: WirelessPath,
        mode: StopMode,
        inputs: &mut VecDeque<WaitInput>,
    ) {
        let Some(hosted) = self.vehicle_wait.paths.get_mut(&path) else {
            inputs.push_back(stopped(path));
            return;
        };
        hosted.grant = None;
        let run = hosted.run;
        WaitNote::Stopped(path).write();
        if let Err(error) = librehup_aosp_wireless::stop_path(run, wireless_stop_mode(mode)) {
            self.emit(Event::WaitFailed(WaitFailure::StopPath(error)));
        }
    }

    fn project_wirelessly(
        &mut self,
        vehicle: &PairedVehicle,
        path: WirelessPath,
        inputs: &mut VecDeque<WaitInput>,
    ) {
        let lost = WaitInput::ProjectionEnded(ProjectionEnd::Lost);
        let Some(connection) = self.vehicle_wait.connection.take() else {
            self.disarm_safe_mode();
            inputs.push_back(lost);
            return;
        };
        let WirelessSession { id, transport } = match self.coordinator.wait_connected() {
            Ok(Some(session)) => session,
            Ok(None) => {
                self.disarm_safe_mode();
                inputs.push_back(lost);
                return;
            }
            Err(_) => {
                self.disarm_safe_mode();
                self.emit(Event::CompositionFailed(
                    CompositionError::SessionIdsExhausted,
                ));
                inputs.push_back(lost);
                return;
            }
        };
        WaitNote::Connected(path).write();
        self.emit(Event::WirelessConnected {
            vehicle: vehicle.clone(),
            id,
        });
        let identity_store = self.vehicle_certificate.shared_store();
        let mode = self.take_projection_mode();
        match session::start_wireless(
            connection,
            transport,
            id,
            mode,
            &mut self.platform.material,
            identity_store.as_ref(),
            &self.messages,
        ) {
            Ok(session) => {
                self.vehicle_wait.session = Some(id);
                self.session_started(session, vehicle.name.clone());
            }
            Err(failure) => {
                self.emit(Event::SessionStartFailed {
                    id,
                    transport: failure.transport,
                    error: failure.error,
                });
                self.record_session_cleanup(id);
                inputs.push_back(lost);
            }
        }
    }

    fn load_wait(&mut self) {
        if !matches!(self.vehicle_wait.memory, Memory::Unread) {
            return;
        }
        let file = match RememberedVehicleFile::locate() {
            Ok(file) => file,
            Err(error) => {
                self.vehicle_wait.memory = Memory::Unavailable;
                self.emit(Event::WaitFailed(WaitFailure::LocateMemory(error)));
                return;
            }
        };
        let saved = match file.read() {
            Ok(Some(decoded)) => {
                if decoded.network_unreadable {
                    WaitNote::NetworkUnreadable.write();
                }
                Some(decoded.vehicle)
            }
            Ok(None) => None,
            Err(error) => {
                self.emit(Event::WaitFailed(WaitFailure::ReadMemory(error)));
                None
            }
        };
        if let Some(vehicle) = &saved {
            self.vehicle_wait.state.seed_remembered(vehicle.clone());
        }
        self.vehicle_wait.memory = Memory::Stored(file);
        self.vehicle_wait.saved = saved;
    }

    fn save_memory(&mut self) {
        let (Memory::Stored(file), Some(wait)) =
            (&self.vehicle_wait.memory, self.vehicle_wait.state.wait())
        else {
            return;
        };
        if self.vehicle_wait.saved.as_ref() == Some(wait.memory()) {
            return;
        }
        match file.save(wait.memory()) {
            Ok(()) => self.vehicle_wait.saved = Some(wait.memory().clone()),
            Err(error) => self.emit(Event::WaitFailed(WaitFailure::SaveMemory(error))),
        }
    }

    fn publish_remembered_vehicle(&mut self) {
        let Some(current) = self
            .vehicle_wait
            .state
            .wait()
            .map(|wait| wait.memory().vehicle().clone())
        else {
            return;
        };
        if self.vehicle_wait.published_vehicle.as_ref() == Some(&current) {
            return;
        }
        self.vehicle_wait.published_vehicle = Some(current.clone());
        self.emit(Event::RememberedVehicle(current));
    }

    fn publish_wait(&mut self) {
        if let Some((vehicle, shown)) = self.vehicle_wait.state.take_wait_shown() {
            self.emit(Event::WaitShown { vehicle, shown });
        }
    }

    pub(super) fn publish_live_status(&mut self) {
        if let Some(status) = self.vehicle_wait.state.take_live_status_at(boot_now()) {
            self.emit(Event::LiveStatusChanged(status));
        }
    }

    pub(super) fn publish_due_live_status(&mut self) {
        if !self.device_screen_visible || self.platform.active.is_some() {
            return;
        }
        if let Some(status) = self.vehicle_wait.state.take_due_live_status_at(boot_now()) {
            self.emit(Event::LiveStatusChanged(status));
        }
    }

    pub(super) fn next_live_status_refresh(&self) -> Option<Duration> {
        if !self.device_screen_visible || self.platform.active.is_some() {
            return None;
        }
        let now = boot_now()?;
        self.vehicle_wait.state.next_refresh_delay(now)
    }
}

fn boot_now() -> Option<BootInstant> {
    match boot_time_now() {
        Ok(since_boot) => Some(BootInstant::from_boot_duration(since_boot)),
        Err(error) => {
            log_warning("cannot read boot clock for wireless status", &error);
            None
        }
    }
}

pub(super) const fn projection_end(outcome: &Result<Outcome, DriveError>) -> ProjectionEnd {
    match outcome {
        Ok(Outcome::SessionEnded(SessionEnd::VehicleRequest {
            reason: ShutdownReason::UserSelection,
        })) => ProjectionEnd::ByPersonOnVehicle,
        Ok(Outcome::SessionEnded(_) | Outcome::StreamClosed) | Err(_) => ProjectionEnd::Lost,
    }
}

fn path_start(path: WirelessPath, memory: &RememberedVehicle) -> Option<PathStart> {
    let vehicle = memory.vehicle().address.clone();
    match path {
        WirelessPath::Listen => Some(PathStart::Listen(vehicle)),
        WirelessPath::RememberedWifi => memory.network().cloned().map(PathStart::RememberedWifi),
        WirelessPath::Dial => Some(PathStart::Dial(vehicle)),
    }
}

const fn wait_audio_profile(profile: AudioProfile) -> WaitAudioProfile {
    match profile {
        AudioProfile::HandsFree => WaitAudioProfile::HandsFree,
        AudioProfile::Media => WaitAudioProfile::Media,
    }
}

const fn wireless_path_kind(path: WirelessPath) -> WirelessPathKind {
    match path {
        WirelessPath::Listen => WirelessPathKind::Listen,
        WirelessPath::RememberedWifi => WirelessPathKind::RememberedWifi,
        WirelessPath::Dial => WirelessPathKind::Dial,
    }
}

fn wireless_stop_mode(mode: StopMode) -> WirelessStopMode {
    match mode {
        StopMode::Normal => WirelessStopMode::Normal,
        StopMode::HandoverWifi { claimant, vehicle } => WirelessStopMode::HandoverWifi {
            claimant: wireless_path_kind(claimant),
            vehicle,
        },
    }
}

const fn stopped(path: WirelessPath) -> WaitInput {
    WaitInput::PathEnded {
        path,
        result: PathResult::Stopped,
    }
}

const fn failed(path: WirelessPath) -> WaitInput {
    WaitInput::PathEnded {
        path,
        result: PathResult::Failed(FailureReason::ConnectionFailed),
    }
}
