// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeSet;
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use librehup_aap_driver::{DriverEvent, Outcome};
use librehup_aap_session::Authenticated;
use librehup_aosp_host::launcher::Lifecycle;
use librehup_aosp_host::{EntryError, LOG_TAG, Priority, Reply, log_warning, write_log};
use librehup_aosp_hosted_apps::{BinderError, PlatformBinder, PlatformWindows};
use librehup_aosp_media_sessions::read_app;
use librehup_aosp_permissions::{Permission, SessionAccessChanged};
use librehup_aosp_playback_capture::{AskId, ConsentScreen, EndedCapture};
use librehup_aosp_screen::SystemLookChange;
use librehup_aosp_service::ForegroundError;
use librehup_aosp_templated_app_host::{
    HostedTemplatedAppChange, PlatformTemplatedApps, TemplatedAppChange, TemplatedAppHost,
    TemplatedAppHostError, TemplatedAppsError, TemplatedAppsHostId,
};
use librehup_aosp_wireless::{PathReport, PathRun, VehicleSignal};
use librehup_aosppriv_audio_policy::PlaybackReport;
use librehup_aosppriv_hosted_activities::{
    DisplayActivityForegrounded, DisplayEmptied, FieldReport,
};
use librehup_cause_chain::CauseChain;
use librehup_hosted_apps::{Change, HostedApps, HostingError};
use librehup_hosted_audio::{VehicleAudioChannel, VehicleAudioEvent};
use librehup_media_core::{MediaAction, PackageName, TransportAction};
use librehup_media_sessions::DeviceSessionChange;
use librehup_notifications::DeviceNotificationChange;
use librehup_projection_api::{
    ProjectionMode, SessionId, Transport, TransportKind, UnlockPromptState,
};
use librehup_screens_taskbar::ShownTrack;
use librehup_settings_core::{
    AppAccess, AppAccessKey, AppAccessPolicy, DeviceStatusChange, IntegrationsAction, ManagedApp,
};
use librehup_shell_model::ProviderId;
use librehup_templated_apps::{
    MapViewport, TemplatedAppId, TemplatedAppInteraction, VehicleDisplay,
};
use librehup_usb_transport::{AccessoryStream, OpenError as AccessoryOpenError, UsbCable};
use librehup_vehicle_audio::{VehicleAudioUpdate, vehicle_audio_event};
use librehup_vehicle_data::VehicleDataSubscriber;
use librehup_vehicle_memory::VehicleName;
use librehup_vehicle_video::RunId;
use librehup_wireless_transport::PairedVehicle;
use librehup_wireless_wait::{WaitInput, WirelessPath};

use crate::aap_identity::{CertificateChange, CertificateUpdateReport, VehicleCertificateKeeper};
use crate::app_access_file::{
    AppAccessFile, AppAccessSaver, AppAccessTracker, LoadedAppAccess, SaveAck, SaveFailureOutcome,
    VersionedAppAccess, VersionedAppAccessFailure,
};
use crate::app_identities::AppIdentities;
use crate::audio_thread::AudioThread;
use crate::certificate_rejection::rejects_certificate;
use crate::coordinator::{
    ConsentError, Coordinator, Platform, ServiceStartError, StartError, StopOutcome,
};
use crate::file_keeper::FileKeeper;
use crate::hosted_activities::ActivityHosting;
use crate::inbox::Inbox;
use crate::integrations_status::integrations_status;
use crate::managed_apps;
use crate::material::MaterialCache;
use crate::notifications_session::NotificationsSession;
use crate::now_playing::MadeCover;
use crate::now_playing_relay::NowPlayingRelay;
use crate::other_apps_audio::{CaptureStores, ConsentOutcome, OtherAppsAudio};
use crate::platform_covers::CoverError;
use crate::receiver_bench::{ReceiverBench, ReceiverListening};
use crate::remembered_usb_vehicles_file::RememberedUsbVehiclesStore;
use crate::service::Foreground;
use crate::session::{self, ActiveSession};
use crate::session_keys::{KeyEventNote, KeyRouting, key_event_note, route_key};
use crate::session_playback::{log_playback_event, needs_track};
use crate::session_security::SessionSecurityState;
use crate::templated_app_hosting::{OpenedTemplatedApps, TemplatedAppHosting};
use crate::usb_guard::UsbGuard;
use crate::vehicle_certificate::VehicleCertificateStatus;
use crate::vehicle_media_sources::VehicleMediaSources;
use crate::vehicle_services::DriveError;
use crate::vehicle_session::{RetiringRun, VehicleSession};
use crate::worker::notifications::NotificationSettingsStore;
pub(crate) use crate::worker::notifications::NotificationsMessage;
pub(crate) use crate::worker::security::SecurityMessage;
use crate::worker::security::SecuritySettingsStore;
pub(crate) use crate::worker::usb_guard::UsbGuardMessage;
use crate::worker::vehicle_wait::VehicleWaitHost;
use crate::{
    AppAccessFailure, CardsOnHomeFailure, CompositionError, Event, HomeAppsFailure,
    HostedAppsFailure, HostedAudioFailure, IntegrationsFailure, NotificationsAskFailure,
    NowPlayingFailure, PlaybackCaptureFailure, ReceiverBenchReport, ServiceFailure,
    SettingsFailure, TemplatedAppsFailure, VehicleMediaFailure, VehicleScreenFailure,
    VehicleVideoError, service,
};

mod notifications;
mod security;
mod usb_guard;
mod vehicle_wait;

pub(crate) enum WorkerMessage {
    Lifecycle(Lifecycle),
    AccessoryOpenFailed(AccessoryOpenError),
    Stream {
        transport: Transport,
        stream: AccessoryStream,
    },
    VehicleSignal(VehicleSignal),
    UsbCable(UsbCable),
    UsbGuard(UsbGuardMessage),
    PathReport {
        path: WirelessPath,
        run: PathRun,
        report: PathReport,
    },
    SessionEvent {
        id: SessionId,
        event: DriverEvent,
    },
    SessionFinished {
        id: SessionId,
        outcome: Result<Outcome, DriveError>,
    },
    ConnectWireless {
        vehicle: PairedVehicle,
        reply: Reply<Result<(), CompositionError>>,
    },
    Consent {
        id: SessionId,
        reply: Reply<Result<(), CompositionError>>,
    },
    Stop(Reply<Result<(), CompositionError>>),
    ProjectionMode(ProjectionModeMessage),
    VehicleRunEnded {
        id: SessionId,
        run: RunId,
        failures: Vec<VehicleVideoError>,
    },
    VehicleScreenFailed {
        id: SessionId,
        failure: VehicleScreenFailure,
    },
    HostedApp(Change<BinderError>),
    DeviceMedia(DeviceSessionChange),
    DeviceNotifications(DeviceNotificationChange),
    Notifications(NotificationsMessage),
    ControlShownMedia(TransportAction),
    OpenNowPlaying(SessionId),
    OpenProjectedApp {
        id: SessionId,
        app: ProviderId,
    },
    TemplatedApps(TemplatedAppMessage),
    HostedAudioFailed(HostedAudioFailure),
    CoverMade(MadeCover<CoverError>),
    NowPlayingFailed(NowPlayingFailure),
    ReceiverBench(ReceiverBenchReport),
    CardsOnHomeFailed(CardsOnHomeFailure),
    HomeAppsFailed(HomeAppsFailure),
    SettingsFailed(SettingsFailure),
    AppAccess(AppAccessMessage),
    Security(SecurityMessage),
    DeviceLockChanged(bool),
    Integration(IntegrationsAction),
    SessionAccessChanged(SessionAccessChanged),
    CaptureConsentOpened(ConsentScreen),
    CaptureConsentAnswered {
        ask: AskId,
        screen: ConsentScreen,
        outcome: ConsentOutcome,
    },
    CaptureEnded(EndedCapture),
    RerouteEnded {
        channel: VehicleAudioChannel,
        ended: EndedCapture,
    },
    OtherAppsPlaybackReported(PlaybackReport),
    PlaybackCaptureFailed(PlaybackCaptureFailure),
    SystemLook(SystemLookChange),
    DeviceStatus(DeviceStatusChange),
    DisplayEmptied(DisplayEmptied),
    DisplayActivityForegrounded(DisplayActivityForegrounded),
    FieldShown(FieldReport),
    VehicleCertificate(VehicleCertificateMessage),
    DeviceScreenVisible(bool),
}

pub(crate) enum ProjectionModeMessage {
    Set {
        mode: ProjectionMode,
        reply: Reply<Result<(), CompositionError>>,
    },
    ArmSafe(Reply<Result<(), CompositionError>>),
    DisarmSafe(Reply<Result<(), CompositionError>>),
}

pub(crate) enum TemplatedAppMessage {
    Changed(HostedTemplatedAppChange),
    Display {
        id: SessionId,
        display: VehicleDisplay,
    },
    Interaction {
        id: SessionId,
        app: TemplatedAppId,
        interaction: TemplatedAppInteraction,
    },
    Open {
        id: SessionId,
        app: TemplatedAppId,
    },
    Shown {
        id: SessionId,
        apps: BTreeSet<TemplatedAppId>,
    },
    MapsShown {
        id: SessionId,
        changed: Vec<(TemplatedAppId, Option<MapViewport>)>,
    },
    VehicleDataChanged(SessionId),
}

pub(crate) enum VehicleCertificateMessage {
    Change {
        request: VehicleCertificateRequest,
        reply: Reply<Result<(), CompositionError>>,
    },
    Read(Reply<Result<VehicleCertificateStatus, CompositionError>>),
    RunEnded(Option<Box<CertificateUpdateReport>>),
}

pub(crate) enum AppAccessMessage {
    SaveFailed(VersionedAppAccessFailure),
    Saved {
        revision: u64,
        policy: AppAccessPolicy,
    },
    Read(Reply<Result<AppAccessPolicy, CompositionError>>),
    Set {
        key: AppAccessKey,
        access: AppAccess,
        reply: Reply<Result<AppAccessPolicy, CompositionError>>,
    },
    SetLockAll {
        lock_all: bool,
        reply: Reply<Result<AppAccessPolicy, CompositionError>>,
    },
    ListManagedApps(Reply<Result<Vec<ManagedApp>, CompositionError>>),
    ManagedAppsListed {
        result: Result<Vec<ManagedApp>, CompositionError>,
        reply: Reply<Result<Vec<ManagedApp>, CompositionError>>,
    },
    UnlockPrompt {
        id: SessionId,
        run: RunId,
        state: UnlockPromptState,
    },
    FallbackMediaKey {
        id: SessionId,
        action: MediaAction,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum VehicleCertificateRequest {
    Allow,
    CheckForUpdate,
    RevokeConsent,
    Remove,
}

pub(crate) struct Worker {
    messages: Inbox<WorkerMessage>,
    events: Box<dyn FnMut(Event) + Send>,
    coordinator: Coordinator,
    platform: AospComposition,
    vehicle_wait: VehicleWaitHost,
    pending_consent: Option<PendingConsent>,
    hosted_apps: HostedApps<PlatformBinder>,
    hosted_app_identities: AppIdentities,
    templated_apps: Option<TemplatedAppHosting>,
    vehicle_media: VehicleMediaSources,
    now_playing: NowPlayingRelay,
    audio: AudioThread,
    other_apps_audio: OtherAppsAudio,
    receiver_bench: ReceiverBench,
    vehicle_certificate: VehicleCertificateKeeper,
    app_access: Option<AppAccessStore>,
    security_settings: Option<SecuritySettingsStore>,
    security: SessionSecurityState,
    remembered_usb_vehicles: Option<RememberedUsbVehiclesStore>,
    usb_guard: UsbGuard,
    notification_settings: Option<NotificationSettingsStore>,
    notifications: NotificationsSession,
    retiring_runs: Vec<RetiringRun>,
    device_screen_visible: bool,
    projection_mode: ProjectionMode,
    armed_safe_mode: bool,
}

struct AppAccessStore {
    keeper: FileKeeper<AppAccessSaver>,
    writable: bool,
    tracker: AppAccessTracker,
}

struct PendingConsent {
    id: SessionId,
    stream: AccessoryStream,
}

#[derive(Default)]
struct AospComposition {
    material: MaterialCache,
    foreground: Option<Foreground>,
    active: Option<ActiveSession>,
}

impl AospComposition {
    fn active_session(&mut self, id: SessionId) -> Option<&mut ActiveSession> {
        self.active.as_mut().filter(|active| active.id == id)
    }
}

impl Platform for AospComposition {
    type Error = CompositionError;

    fn missing_grants(
        &mut self,
        required: &BTreeSet<Permission>,
    ) -> Result<BTreeSet<Permission>, Self::Error> {
        librehup_aosp_permissions::missing_grants(required)
            .map_err(CompositionError::PermissionQuery)
    }

    fn start_service(&mut self) -> Result<(), ServiceStartError<Self::Error>> {
        let foreground = service::start().map_err(|failure| match failure {
            ServiceFailure::Request(EntryError::Process(
                ForegroundError::NotAllowedInBackground,
            )) => ServiceStartError::NotAllowedInBackground(CompositionError::Service(failure)),
            ServiceFailure::ReadLanguage(_)
            | ServiceFailure::Request(_)
            | ServiceFailure::Start(_)
            | ServiceFailure::StartAnswerStopped(_)
            | ServiceFailure::Stop(_) => {
                ServiceStartError::Failed(CompositionError::Service(failure))
            }
        })?;
        self.foreground = Some(foreground);
        Ok(())
    }

    fn stop_service(&mut self) -> Result<(), Self::Error> {
        self.foreground = None;
        service::stop().map_err(CompositionError::Service)
    }

    fn stop_session(&mut self, id: SessionId) -> Result<(), Self::Error> {
        let active = self
            .active
            .as_mut()
            .ok_or(CompositionError::SessionNotActive(id))?;
        if active.id != id {
            return Err(CompositionError::SessionNotActive(id));
        }
        log_session_info(&format!(
            "session {} stop_session initiated (requesting AAP shutdown)",
            id.as_u64()
        ));
        for failure in active.vehicle.end() {
            log_warning("the vehicle video of the stopping session failed", &failure);
        }
        active
            .commands
            .shutdown()
            .map_err(CompositionError::Command)
    }
}

impl Drop for ActiveSession {
    fn drop(&mut self) {
        log_session_info(&format!(
            "session {} ActiveSession dropping",
            self.id.as_u64()
        ));
        if self.thread.is_some()
            && let Err(failure) = self.commands.shutdown()
            && !failure.is_session_gone()
        {
            log_warning("cannot shut down the ending session", &failure);
        }
        for failure in self.vehicle.end() {
            log_warning("the vehicle video of the ending session failed", &failure);
        }
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            log_warning(
                "the ending session did not stop cleanly",
                &SessionThreadPanicked(self.id),
            );
        }
    }
}

#[derive(Debug)]
struct SessionThreadPanicked(SessionId);

impl Display for SessionThreadPanicked {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "the thread of AAP session {} panicked",
            self.0.as_u64()
        )
    }
}

impl StdError for SessionThreadPanicked {}

impl Drop for Worker {
    fn drop(&mut self) {
        self.notifications.clear_ram();
        if let Err(error) = self.coordinator.stop(&mut self.platform) {
            log_warning("cannot stop the operation of the ending worker", &error);
        }
        self.pending_consent = None;
    }
}

struct NextWake {
    delay: Duration,
    refresh_live_status: bool,
}

impl Worker {
    pub(crate) fn new(
        messages: Inbox<WorkerMessage>,
        events: Box<dyn FnMut(Event) + Send>,
        audio: AudioThread,
        now_playing: NowPlayingRelay,
        initial_device_locked: bool,
    ) -> Self {
        Self {
            other_apps_audio: OtherAppsAudio::new(messages.clone()),
            messages,
            events,
            coordinator: Coordinator::new(),
            platform: AospComposition::default(),
            vehicle_wait: VehicleWaitHost::default(),
            pending_consent: None,
            hosted_apps: HostedApps::new(librehup_aosp_hosted_apps::contract()),
            hosted_app_identities: AppIdentities::new(),
            templated_apps: None,
            vehicle_media: VehicleMediaSources::new(),
            now_playing,
            audio,
            receiver_bench: ReceiverBench::new(),
            vehicle_certificate: VehicleCertificateKeeper::default(),
            app_access: None,
            security_settings: None,
            security: SessionSecurityState::new(initial_device_locked),
            remembered_usb_vehicles: None,
            usb_guard: UsbGuard::new(),
            notification_settings: None,
            notifications: NotificationsSession::new(),
            retiring_runs: Vec::new(),
            device_screen_visible: false,
            projection_mode: ProjectionMode::Normal,
            armed_safe_mode: false,
        }
    }

    pub(crate) fn run(mut self, receiver: &Receiver<WorkerMessage>) {
        loop {
            let next = match self.next_wake() {
                Some(wake) => match receiver.recv_timeout(wake.delay) {
                    Ok(message) => Some(message),
                    Err(RecvTimeoutError::Timeout) => {
                        self.reap_due_video_stops(Instant::now());
                        if wake.refresh_live_status {
                            self.publish_live_status();
                        } else {
                            self.publish_due_live_status();
                        }
                        continue;
                    }
                    Err(RecvTimeoutError::Disconnected) => break,
                },
                None => receiver.recv().ok(),
            };
            let Some(message) = next else {
                break;
            };
            self.message(message);
            self.reap_due_video_stops(Instant::now());
            self.publish_due_live_status();
        }
    }

    fn next_wake(&self) -> Option<NextWake> {
        let status_wait = self.next_live_status_refresh();
        let stop_wait = self
            .next_stop_deadline()
            .map(|deadline| deadline.saturating_duration_since(Instant::now()));
        match (status_wait, stop_wait) {
            (Some(status), Some(stop)) => Some(NextWake {
                delay: status.min(stop),
                refresh_live_status: status <= stop,
            }),
            (Some(status), None) => Some(NextWake {
                delay: status,
                refresh_live_status: true,
            }),
            (None, Some(stop)) => Some(NextWake {
                delay: stop,
                refresh_live_status: false,
            }),
            (None, None) => None,
        }
    }

    fn next_stop_deadline(&self) -> Option<Instant> {
        let active_deadline = self
            .platform
            .active
            .as_ref()
            .and_then(|active| active.vehicle.next_stop_deadline());
        let retiring_deadline = self.retiring_runs.iter().map(RetiringRun::deadline).min();
        match (active_deadline, retiring_deadline) {
            (Some(left), Some(right)) => Some(left.min(right)),
            (left, right) => left.or(right),
        }
    }

    fn reap_due_video_stops(&mut self, now: Instant) {
        let now_playing = (!self.security.is_session_locked())
            .then(|| self.now_playing.taskbar())
            .flatten();
        if let Some(active) = self.platform.active.as_mut() {
            let id = active.id;
            let failures = active.vehicle.reap_timed_out_stop(now, now_playing);
            for error in failures {
                self.emit(Event::VehicleVideoFailed { id, error });
            }
        }
        let mut index = 0;
        while index < self.retiring_runs.len() {
            if self.retiring_runs[index].is_finished() {
                self.retiring_runs.swap_remove(index).finish();
            } else if now >= self.retiring_runs[index].deadline() {
                self.retiring_runs.swap_remove(index).finish_timed_out();
            } else {
                index += 1;
            }
        }
    }

    fn push_retiring_run(&mut self, retiring: RetiringRun) {
        let now = Instant::now();
        self.reap_due_video_stops(now);
        if retiring.is_finished() {
            retiring.finish();
        } else if now >= retiring.deadline() {
            retiring.finish_timed_out();
        } else {
            self.retiring_runs.push(retiring);
        }
    }

    fn emit(&mut self, event: Event) {
        (self.events)(event);
    }

    fn message(&mut self, message: WorkerMessage) {
        match message {
            WorkerMessage::Lifecycle(lifecycle) => self.lifecycle(lifecycle),
            WorkerMessage::AccessoryOpenFailed(error) => {
                self.emit(Event::AccessoryOpenFailed(error));
            }
            WorkerMessage::Stream { transport, stream } => self.await_consent(transport, stream),
            WorkerMessage::VehicleSignal(signal) => self.vehicle_signal(signal),
            WorkerMessage::UsbCable(cable) => self.usb_cable(cable),
            WorkerMessage::UsbGuard(message) => self.usb_guard_message(message),
            WorkerMessage::PathReport { path, run, report } => {
                self.path_reported(path, run, report);
            }
            WorkerMessage::SessionEvent { id, event } => self.session_event(id, event),
            WorkerMessage::SessionFinished { id, outcome } => {
                self.session_finished(id, outcome);
            }
            WorkerMessage::ConnectWireless { vehicle, reply } => {
                self.connect_tapped(vehicle);
                reply.send(Ok(()));
            }
            WorkerMessage::Consent { id, reply } => reply.send(self.consent(id)),
            WorkerMessage::Stop(reply) => reply.send(self.stop()),
            WorkerMessage::ProjectionMode(message) => self.projection_mode_message(message),
            WorkerMessage::VehicleRunEnded { id, run, failures } => {
                self.vehicle_run_ended(id, run, failures);
            }
            WorkerMessage::VehicleScreenFailed { id, failure } => {
                self.emit(Event::VehicleScreenFailed { id, failure });
            }
            WorkerMessage::HostedApp(change) => self.hosted_app_changed(change),
            WorkerMessage::DeviceMedia(change) => {
                self.vehicle_media.apply(change);
                self.show_now_playing();
            }
            WorkerMessage::DeviceNotifications(change) => self.device_notification_changed(change),
            WorkerMessage::Notifications(message) => self.notifications_message(message),
            WorkerMessage::ControlShownMedia(wanted) => self.control_shown_media(wanted),
            WorkerMessage::OpenNowPlaying(id) => self.open_now_playing(id),
            WorkerMessage::OpenProjectedApp { id, app } => self.open_projected_app(id, &app),
            WorkerMessage::TemplatedApps(message) => self.templated_app_message(message),
            WorkerMessage::HostedAudioFailed(failure) => {
                self.emit(Event::HostedAudioFailed(failure));
            }
            WorkerMessage::CoverMade(made) => self.cover_made(made),
            WorkerMessage::NowPlayingFailed(failure) => self.emit(Event::NowPlayingFailed(failure)),
            WorkerMessage::ReceiverBench(report) => self.emit(Event::ReceiverBench(report)),
            WorkerMessage::CardsOnHomeFailed(failure) => {
                self.emit(Event::CardsOnHomeFailed(failure));
            }
            WorkerMessage::HomeAppsFailed(failure) => self.emit(Event::HomeAppsFailed(failure)),
            WorkerMessage::SettingsFailed(failure) => self.emit(Event::SettingsFailed(failure)),
            WorkerMessage::AppAccess(message) => self.app_access_message(message),
            WorkerMessage::Security(message) => self.security_message(message),
            WorkerMessage::DeviceLockChanged(locked) => self.device_lock_changed(locked),
            WorkerMessage::Integration(action) => self.integration_action(action),
            WorkerMessage::SessionAccessChanged(SessionAccessChanged) => {
                self.show_integrations();
            }
            WorkerMessage::CaptureConsentOpened(screen) => {
                self.other_apps_audio.consent_opened(screen, &self.audio);
            }
            WorkerMessage::CaptureConsentAnswered {
                ask,
                screen,
                outcome,
            } => self
                .other_apps_audio
                .consent_answered(ask, screen, outcome, &self.audio),
            WorkerMessage::CaptureEnded(ended) => {
                self.other_apps_audio.capture_ended(ended, &self.audio);
            }
            WorkerMessage::RerouteEnded { channel, ended } => {
                self.other_apps_audio
                    .reroute_ended(channel, ended, &self.audio);
            }
            WorkerMessage::OtherAppsPlaybackReported(report) => {
                self.other_apps_audio.playback_reported(report, &self.audio);
            }
            WorkerMessage::PlaybackCaptureFailed(failure) => {
                self.emit(Event::PlaybackCaptureFailed(failure));
            }
            WorkerMessage::SystemLook(change) => {
                self.follow_on_vehicle(|vehicle| vehicle.follow_system_look(change));
            }
            WorkerMessage::DeviceStatus(change) => self.follow_device_status(change),
            WorkerMessage::DisplayEmptied(emptied) => {
                self.follow_on_vehicle(|vehicle| vehicle.follow_emptied_display(emptied));
            }
            WorkerMessage::DisplayActivityForegrounded(foregrounded) => {
                self.follow_on_vehicle(|vehicle| {
                    vehicle.follow_foregrounded_activity(foregrounded);
                });
            }
            WorkerMessage::FieldShown(report) => {
                self.follow_on_vehicle(|vehicle| vehicle.follow_field(report));
            }
            WorkerMessage::VehicleCertificate(message) => self.vehicle_certificate_message(message),
            WorkerMessage::DeviceScreenVisible(visible) => self.device_screen_visible(visible),
        }
    }

    fn cover_made(&mut self, made: MadeCover<CoverError>) {
        for failure in self.now_playing.made(made) {
            self.emit(Event::NowPlayingFailed(failure));
        }
        self.show_now_playing();
    }

    fn device_screen_visible(&mut self, visible: bool) {
        self.device_screen_visible = visible;
        if visible {
            self.publish_live_status();
        }
    }

    pub(super) fn take_projection_mode(&mut self) -> ProjectionMode {
        let armed = std::mem::replace(&mut self.armed_safe_mode, false);
        if matches!(self.projection_mode, ProjectionMode::Safe) || armed {
            ProjectionMode::Safe
        } else {
            ProjectionMode::Normal
        }
    }

    fn projection_mode_message(&mut self, message: ProjectionModeMessage) {
        match message {
            ProjectionModeMessage::Set { mode, reply } => {
                self.set_projection_mode(mode);
                reply.send(Ok(()));
            }
            ProjectionModeMessage::ArmSafe(reply) => {
                self.arm_safe_mode();
                reply.send(Ok(()));
            }
            ProjectionModeMessage::DisarmSafe(reply) => {
                self.disarm_safe_mode();
                reply.send(Ok(()));
            }
        }
    }

    fn set_projection_mode(&mut self, mode: ProjectionMode) {
        self.projection_mode = mode;
        if mode == ProjectionMode::Normal {
            self.armed_safe_mode = false;
        }
        log_session_info(&format!("projection mode override set to {mode:?}"));
        self.emit(Event::ProjectionModeChanged(mode));
    }

    fn arm_safe_mode(&mut self) {
        self.armed_safe_mode = true;
        log_session_info("safe mode armed for next projection session");
    }

    pub(super) fn disarm_safe_mode(&mut self) {
        if std::mem::replace(&mut self.armed_safe_mode, false) {
            log_session_info("one-shot safe mode disarmed");
        }
    }

    fn session_event(&mut self, id: SessionId, event: DriverEvent) {
        self.follow_certificate(&event);
        self.follow_vehicle(id, &event);
        if !self.is_safe_session(id) {
            self.follow_audio(id, &event);
            self.follow_playback(id, &event);
            self.follow_keys(id, &event);
        }
        self.emit(Event::Session { id, event });
    }

    fn is_safe_session(&self, id: SessionId) -> bool {
        self.platform
            .active
            .as_ref()
            .is_some_and(|active| active.id == id && active.mode == ProjectionMode::Safe)
    }

    fn follow_on_vehicle(&self, follow: impl FnOnce(&VehicleSession)) {
        if let Some(active) = &self.platform.active
            && active.mode == ProjectionMode::Normal
        {
            follow(&active.vehicle);
        }
    }

    fn lifecycle(&mut self, lifecycle: Lifecycle) {
        match lifecycle {
            Lifecycle::Destroyed => self.launcher_destroyed(),
            Lifecycle::Created => self.launch(),
            Lifecycle::Started => self.launcher_started(),
            Lifecycle::Resumed => self.launcher_resumed(),
        }
    }

    fn launcher_destroyed(&mut self) {
        self.disarm_safe_mode();
        if let Err(failure) = self.receiver_bench.stop() {
            self.emit(Event::ReceiverBench(ReceiverBenchReport::Failed(failure)));
        }
    }

    fn launcher_resumed(&mut self) {
        self.emit(Event::LauncherResumed);
        let change = self.vehicle_certificate.resumed(&self.messages);
        self.vehicle_certificate_changed(change);
        self.resumed_notifications();
        self.publish_live_status();
    }

    fn vehicle_certificate_message(&mut self, message: VehicleCertificateMessage) {
        let keeper = &mut self.vehicle_certificate;
        let change = match message {
            VehicleCertificateMessage::Change { request, reply } => {
                let change = match request {
                    VehicleCertificateRequest::Allow => keeper.allow(&self.messages),
                    VehicleCertificateRequest::CheckForUpdate => keeper.check(&self.messages),
                    VehicleCertificateRequest::RevokeConsent => keeper.revoke_consent(),
                    VehicleCertificateRequest::Remove => keeper.remove(),
                };
                reply.send(Ok(()));
                change
            }
            VehicleCertificateMessage::Read(reply) => {
                reply.send(Ok(keeper.status()));
                return;
            }
            VehicleCertificateMessage::RunEnded(report) => {
                keeper.run_ended(report.as_deref(), &self.messages)
            }
        };
        self.vehicle_certificate_changed(change);
    }

    fn vehicle_certificate_changed(&mut self, change: CertificateChange) {
        if change.identity_replaced {
            self.platform.material.invalidate();
            self.ensure_material();
        }
        self.emit(Event::VehicleCertificateChanged(change.status));
        self.show_integrations();
    }

    fn integration_action(&mut self, action: IntegrationsAction) {
        match action {
            IntegrationsAction::NotifyDeviceForMediaAccess => {
                if let Err(error) = service::show_access_notice() {
                    self.emit(Event::IntegrationsFailed(
                        IntegrationsFailure::NotifyDevice(error),
                    ));
                }
                self.show_integrations();
            }
            IntegrationsAction::CheckVehicleCertificate => {
                let change = self.vehicle_certificate.check(&self.messages);
                self.vehicle_certificate_changed(change);
            }
        }
    }

    fn show_integrations(&mut self) {
        if !self
            .platform
            .active
            .as_ref()
            .is_some_and(|active| active.mode == ProjectionMode::Normal)
        {
            return;
        }
        let access = match librehup_aosp_permissions::current_session_access() {
            Ok(access) => Some(access),
            Err(error) => {
                self.emit(Event::IntegrationsFailed(
                    IntegrationsFailure::ReadMediaAccess(error),
                ));
                None
            }
        };
        let status = integrations_status(access, &self.vehicle_certificate.status());
        if let Some(active) = &mut self.platform.active {
            active.vehicle.follow_integrations(status);
        }
    }

    fn ensure_material(&mut self) {
        let store = self.vehicle_certificate.shared_store();
        if let Err(error) = self.platform.material.ensure_loaded(store.as_ref()) {
            self.emit(Event::MaterialFailed(error));
        }
    }

    fn follow_certificate(&mut self, event: &DriverEvent) {
        if let DriverEvent::Session(event) = event
            && event.get::<Authenticated>().is_some()
            && let Some(change) = self.vehicle_certificate.accepted_by_vehicle()
        {
            self.vehicle_certificate_changed(change);
        }
    }

    fn follow_vehicle(&mut self, id: SessionId, event: &DriverEvent) {
        self.with_vehicle(id, |vehicle, now_playing| {
            vehicle.follow(event, now_playing)
        });
    }

    fn follow_audio(&mut self, id: SessionId, event: &DriverEvent) {
        let DriverEvent::Session(event) = event else {
            return;
        };
        if self.platform.active_session(id).is_none() {
            return;
        }
        match vehicle_audio_event(event) {
            Ok(Some(event)) => self.follow_vehicle_audio(id, event),
            Ok(None) => {}
            Err(unplayable) => self.emit(Event::HostedAudioFailed(HostedAudioFailure::Unplayable(
                unplayable,
            ))),
        }
    }

    fn follow_vehicle_audio(&mut self, id: SessionId, update: VehicleAudioUpdate) {
        self.audio.follow(id, update.clone());
        let VehicleAudioUpdate::Channel { channel, event } = update else {
            return;
        };
        match event {
            VehicleAudioEvent::FormatsAccepted { formats, .. } => {
                self.other_apps_audio.vehicle_channel_ready(
                    id,
                    channel,
                    formats.richest(),
                    &self.audio,
                );
            }
            VehicleAudioEvent::Ended => {
                self.other_apps_audio
                    .vehicle_channel_ended(id, channel, &self.audio);
            }
            VehicleAudioEvent::Focus(_) | VehicleAudioEvent::CreditReturned(_) => {}
        }
    }

    fn follow_playback(&mut self, id: SessionId, event: &DriverEvent) {
        if self.platform.active_session(id).is_some() {
            log_playback_event(id, event);
            if needs_track(event) {
                self.show_now_playing();
            }
        }
    }

    fn follow_keys(&mut self, id: SessionId, event: &DriverEvent) {
        let Some(prompt) = self
            .platform
            .active_session(id)
            .map(|active| active.unlock_prompt.state(active.vehicle.active_run_id()))
        else {
            return;
        };
        if let Some(note) = key_event_note(event) {
            log_key_event_note(id, note);
        }
        if self.security.is_session_locked() {
            return;
        }
        match route_key(event, prompt) {
            Some(KeyRouting::Unlock(key)) => {
                if let Some(active) = self.platform.active_session(id) {
                    active.vehicle.follow_unlock_key(key);
                }
            }
            Some(KeyRouting::Media(wanted)) => {
                self.other_apps_audio
                    .media_requested(id, wanted, &self.audio);
                self.control_media(wanted);
            }
            None => {}
        }
    }

    fn app_access_message(&mut self, message: AppAccessMessage) {
        match message {
            AppAccessMessage::SaveFailed(failed) => self.app_access_save_failed(failed),
            AppAccessMessage::Saved { revision, policy } => self.app_access_saved(revision, policy),
            AppAccessMessage::Read(reply) => {
                let result = self.read_app_access();
                match &result {
                    Ok(policy) if !self.notifications.has_app_access() => {
                        self.sync_notifications_app_access(Some(policy.clone()));
                    }
                    Ok(_) => {}
                    Err(_) => self.sync_notifications_app_access(None),
                }
                reply.send(result);
            }
            AppAccessMessage::Set { key, access, reply } => {
                reply.send(self.set_app_access(key, access));
            }
            AppAccessMessage::SetLockAll { lock_all, reply } => {
                reply.send(self.set_app_access_lock_all(lock_all));
            }
            AppAccessMessage::ListManagedApps(reply) => self.spawn_list_managed_apps(reply),
            AppAccessMessage::ManagedAppsListed { result, reply } => reply.send(result),
            AppAccessMessage::UnlockPrompt { id, run, state } => {
                if let Some(active) = self.platform.active_session(id) {
                    let current_run = active.vehicle.active_run_id();
                    active.unlock_prompt.update(current_run, run, state);
                }
            }
            AppAccessMessage::FallbackMediaKey { id, action } => {
                if !self.security.is_session_locked() && self.platform.active_session(id).is_some()
                {
                    self.other_apps_audio
                        .media_requested(id, action, &self.audio);
                    self.control_media(action);
                }
            }
        }
    }

    fn spawn_list_managed_apps(&self, reply: Reply<Result<Vec<ManagedApp>, CompositionError>>) {
        let messages = self.messages.clone();
        let (reply_tx, reply_rx) = std::sync::mpsc::sync_channel(1);
        let started = std::thread::Builder::new()
            .name("managed-apps".to_owned())
            .spawn(move || {
                let Ok(reply) = reply_rx.recv() else {
                    return;
                };
                let result =
                    managed_apps::list_managed_apps().map_err(CompositionError::ListManagedApps);
                messages.post(WorkerMessage::AppAccess(
                    AppAccessMessage::ManagedAppsListed { result, reply },
                ));
            });
        match started {
            Ok(_) => {
                if let Err(std::sync::mpsc::SendError(reply)) = reply_tx.send(reply) {
                    reply.send(Err(CompositionError::WorkerStopped));
                }
            }
            Err(error) => reply.send(Err(CompositionError::StartManagedAppsListing(error))),
        }
    }

    fn app_access_saved(&mut self, revision: u64, policy: AppAccessPolicy) {
        let synced = self
            .app_access
            .as_mut()
            .map(|store| store.tracker.on_saved(revision, policy));
        if let Some(SaveAck::Synced(policy)) = synced {
            self.emit(Event::AppAccessChanged(policy));
        }
    }

    fn app_access_save_failed(&mut self, failed: VersionedAppAccessFailure) {
        let VersionedAppAccessFailure { revision, failure } = failed;
        let outcome = self.app_access.as_mut().map(|store| {
            let outcome = store.tracker.on_save_failed(revision);
            if matches!(
                outcome,
                SaveFailureOutcome::RolledBack(_) | SaveFailureOutcome::KeptStricter(_)
            ) {
                store.keeper.kept().revert(&store.tracker.current_version());
            }
            outcome
        });
        match outcome {
            Some(
                SaveFailureOutcome::RolledBack(policy) | SaveFailureOutcome::KeptStricter(policy),
            ) => {
                if let Some(active) = &mut self.platform.active {
                    active.vehicle.follow_app_access(policy.clone());
                }
                self.sync_notifications_app_access(Some(policy.clone()));
                self.show_now_playing();
                self.emit(Event::AppAccessSaveFailed { failure, policy });
            }
            Some(SaveFailureOutcome::Stale) => {
                log_warning("ignoring superseded app access save failure", &failure);
            }
            None => {}
        }
    }

    fn ensure_app_access(&mut self) -> Result<&mut AppAccessStore, CompositionError> {
        if self
            .app_access
            .as_ref()
            .is_some_and(|store| !store.writable)
        {
            self.app_access = None;
        }
        if self.app_access.is_none() {
            let file = AppAccessFile::locate().map_err(CompositionError::LocateAppAccess)?;
            let LoadedAppAccess {
                policy,
                failures,
                saver,
            } = file.load();
            let writable = saver.is_writable();
            let tracker = AppAccessTracker::new(policy.clone());
            for failure in failures {
                self.emit(Event::AppAccessFailed(failure));
            }
            let saved_messages = self.messages.clone();
            let saver = saver.with_on_saved(move |revision, saved| {
                saved_messages.post(WorkerMessage::AppAccess(AppAccessMessage::Saved {
                    revision,
                    policy: saved,
                }));
            });
            let report = self
                .messages
                .poster(|failed| WorkerMessage::AppAccess(AppAccessMessage::SaveFailed(failed)));
            let initial = VersionedAppAccess {
                revision: 0,
                policy,
            };
            let keeper = FileKeeper::start("app-access", initial, saver, report)
                .map_err(CompositionError::StartAppAccessSaving)?;
            self.app_access = Some(AppAccessStore {
                keeper,
                writable,
                tracker,
            });
        }
        self.app_access
            .as_mut()
            .ok_or(CompositionError::WorkerStopped)
    }

    fn current_app_access(&self) -> AppAccessPolicy {
        self.app_access.as_ref().map_or_else(
            || AppAccessPolicy::new().with_lock_all(true),
            |store| store.tracker.current().clone(),
        )
    }

    fn read_app_access(&mut self) -> Result<AppAccessPolicy, CompositionError> {
        let store = self.ensure_app_access()?;
        if !store.writable {
            return Err(CompositionError::AppAccessUnread);
        }
        Ok(store.tracker.current().clone())
    }

    fn set_app_access(
        &mut self,
        key: AppAccessKey,
        access: AppAccess,
    ) -> Result<AppAccessPolicy, CompositionError> {
        self.update_app_access(|tracker| tracker.stage(key, access))
    }

    fn set_app_access_lock_all(
        &mut self,
        lock_all: bool,
    ) -> Result<AppAccessPolicy, CompositionError> {
        self.update_app_access(|tracker| tracker.stage_lock_all(lock_all))
    }

    fn update_app_access(
        &mut self,
        stage: impl FnOnce(&mut AppAccessTracker) -> VersionedAppAccess,
    ) -> Result<AppAccessPolicy, CompositionError> {
        let writable = self.ensure_app_access()?.writable;
        if !writable {
            self.emit(Event::AppAccessFailed(AppAccessFailure::SaveRefused));
            return Err(CompositionError::AppAccessSave(
                AppAccessFailure::SaveRefused,
            ));
        }
        let updated = {
            let store = self.ensure_app_access()?;
            let staged = stage(&mut store.tracker);
            store.keeper.kept().keep(&staged);
            staged.policy
        };
        if let Some(active) = &mut self.platform.active {
            active.vehicle.follow_app_access(updated.clone());
        }
        self.sync_notifications_app_access(Some(updated.clone()));
        self.show_now_playing();
        self.emit(Event::AppAccessChanged(updated.clone()));
        Ok(updated)
    }

    fn open_now_playing(&mut self, id: SessionId) {
        if self.security.is_session_locked() || self.platform.active_session(id).is_none() {
            return;
        }
        let (shown, failures) =
            (self.vehicle_media).shown_track(&self.hosted_apps, &self.hosted_app_identities);
        self.emit_vehicle_media(failures);
        let Some(binding) = shown else {
            return;
        };
        let provider = self
            .hosted_apps
            .full_screen_apps()
            .find_map(|(service, app)| (app == binding).then(|| ProviderId::from(service)));
        if let Some(provider) = provider {
            let policy = self.current_app_access();
            match policy.access_of_provider(&provider) {
                AppAccess::Hidden => return,
                AppAccess::Locked => {
                    if let Some(active) = self.platform.active_session(id) {
                        active.vehicle.request_open_projected_app(provider);
                    }
                    return;
                }
                AppAccess::Shown => {}
            }
        }
        self.change_hosting(|apps| {
            apps.open_app_of(binding);
            Vec::new()
        });
    }

    fn open_projected_app(&mut self, id: SessionId, app: &ProviderId) {
        if self.security.is_session_locked() || self.platform.active_session(id).is_none() {
            return;
        }
        let mut refused = None;
        self.change_hosting(|apps| {
            refused = apps.open_full_screen(app).err();
            Vec::new()
        });
        if let Some(refusal) = refused {
            self.emit(Event::HostedAppsFailed(HostedAppsFailure::OpenFullScreen {
                app: app.clone(),
                refusal,
            }));
        }
    }

    fn follow_device_status(&self, change: DeviceStatusChange) {
        if let Some(active) = &self.platform.active
            && active.mode == ProjectionMode::Normal
        {
            active.vehicle.follow_device_status(change);
        }
    }

    fn control_shown_media(&mut self, wanted: TransportAction) {
        if self.security.is_session_locked() {
            return;
        }
        let failures = (self.vehicle_media).command_shown(
            &mut self.hosted_apps,
            &self.hosted_app_identities,
            wanted,
        );
        self.emit_vehicle_media(failures);
    }

    fn control_media(&mut self, wanted: MediaAction) {
        let failures = (self.vehicle_media).command(
            &mut self.hosted_apps,
            &self.hosted_app_identities,
            wanted,
        );
        self.emit_vehicle_media(failures);
    }

    fn emit_vehicle_media(&mut self, failures: impl IntoIterator<Item = VehicleMediaFailure>) {
        for failure in failures {
            self.emit(Event::VehicleMediaFailed(failure));
        }
    }

    fn vehicle_run_ended(&mut self, id: SessionId, run: RunId, failures: Vec<VehicleVideoError>) {
        if self.platform.active_session(id).is_some() {
            for error in failures {
                self.emit(Event::VehicleVideoFailed { id, error });
            }
            let now_playing = (!self.security.is_session_locked())
                .then(|| self.now_playing.taskbar())
                .flatten();
            let started_error = self
                .platform
                .active_session(id)
                .and_then(|active| active.vehicle.run_ended(run, now_playing));
            if let Some(error) = started_error {
                self.emit(Event::VehicleVideoFailed { id, error });
            }
        } else {
            if let Some(position) = self
                .retiring_runs
                .iter()
                .position(|retiring| retiring.matches(id, run))
            {
                self.retiring_runs.swap_remove(position).finish();
            }
            for failure in &failures {
                log_warning("the vehicle video of the ending session failed", failure);
            }
        }
    }

    fn with_vehicle(
        &mut self,
        id: SessionId,
        change: impl FnOnce(&mut VehicleSession, Option<&ShownTrack>) -> Vec<VehicleVideoError>,
    ) {
        let now_playing = (!self.security.is_session_locked())
            .then(|| self.now_playing.taskbar())
            .flatten();
        let Some(active) = self.platform.active_session(id) else {
            return;
        };
        for error in change(&mut active.vehicle, now_playing) {
            self.emit(Event::VehicleVideoFailed { id, error });
        }
    }

    fn stop(&mut self) -> Result<(), CompositionError> {
        self.disarm_safe_mode();
        let stopped = self.coordinator.stop(&mut self.platform);
        self.drive_wait(WaitInput::Stop);
        if stopped? == StopOutcome::ConsentCancelled {
            self.pending_consent = None;
        }
        Ok(())
    }

    fn launch(&mut self) {
        self.emit(Event::ProjectionModeChanged(self.projection_mode));
        if let Some(active) = &self.platform.active {
            let (id, mode) = (active.id, active.mode);
            self.emit(Event::SessionProjectionMode { id, mode });
        }
        let change = self.vehicle_certificate.launched(&self.messages);
        self.ensure_material();
        self.vehicle_certificate_changed(change);
        let app_access = match self.read_app_access() {
            Ok(policy) => {
                self.emit(Event::AppAccessChanged(policy.clone()));
                Some(policy)
            }
            Err(CompositionError::AppAccessUnread) => None,
            Err(error) => {
                self.emit(Event::CompositionFailed(error));
                None
            }
        };
        self.launch_notifications(app_access);
        self.launch_security();
        let failure = self.vehicle_media.open_paused_by_vehicle();
        self.emit_vehicle_media(failure);
        self.other_apps_audio
            .launched(CaptureStores::locate(), &self.audio);
        self.subscribe_accessories();
        let messages = self.messages.clone();
        let started = self.receiver_bench.start(&self.messages, move |report| {
            messages.post(WorkerMessage::ReceiverBench(report));
        });
        if let Err(failure) = started {
            self.emit(Event::ReceiverBench(ReceiverBenchReport::Failed(failure)));
        }
        self.vehicle_wait.reset_published_vehicle();
        self.drive_wait(WaitInput::AppOpened);
    }

    fn subscribe_accessories(&mut self) {
        let messages = self.messages.clone();
        let result = librehup_usb_transport::subscribe_accessories(move |outcome| {
            messages.post(match outcome {
                Ok(stream) => WorkerMessage::Stream {
                    transport: Transport::new(stream.transport_id(), TransportKind::Usb),
                    stream,
                },
                Err(error) => WorkerMessage::AccessoryOpenFailed(error),
            });
        });
        if let Err(error) = result {
            self.emit(Event::AccessorySubscriptionFailed(error));
        }
    }

    fn launcher_started(&mut self) {
        if let Err(failure) = ask_for_notifications() {
            self.emit(Event::PermissionRequestFailed(failure));
        }
    }

    fn await_consent(&mut self, transport: Transport, stream: AccessoryStream) {
        self.make_way_for_stream();
        match self
            .coordinator
            .accessory(transport.clone(), &mut self.platform)
        {
            Ok(id) => {
                self.pending_consent = Some(PendingConsent { id, stream });
                self.emit(Event::AwaitingConsent { id, transport });
            }
            Err(StartError::OperationActive) => self.emit(Event::OperationBusy(transport)),
            Err(StartError::SessionIdsExhausted) => {
                self.emit(Event::CompositionFailed(
                    CompositionError::SessionIdsExhausted,
                ));
            }
            Err(StartError::Platform(error)) => self.emit(Event::CompositionFailed(error)),
        }
    }

    fn consent(&mut self, id: SessionId) -> Result<(), CompositionError> {
        let mode = self.take_projection_mode();
        let pending = self
            .pending_consent
            .as_ref()
            .ok_or(CompositionError::Consent(ConsentError::NoActiveOperation))?;
        if pending.id != id {
            return Err(CompositionError::Consent(ConsentError::UnexpectedSession {
                current: pending.id,
                received: id,
            }));
        }
        let transport = self
            .coordinator
            .consent(id)
            .map_err(CompositionError::Consent)?;
        let pending = self
            .pending_consent
            .take()
            .ok_or(CompositionError::Consent(ConsentError::NoActiveOperation))?;
        let identity_store = self.vehicle_certificate.shared_store();
        match session::start_stream(
            pending.stream,
            transport,
            id,
            mode,
            &mut self.platform.material,
            identity_store.as_ref(),
            &self.messages,
        ) {
            Ok(session) => {
                self.session_started(session, None);
                Ok(())
            }
            Err(failure) => {
                self.emit(Event::SessionStartFailed {
                    id,
                    transport: failure.transport,
                    error: failure.error,
                });
                let finished = self.coordinator.session_finished(id, &mut self.platform)?;
                debug_assert!(finished);
                Err(CompositionError::SessionStart(id))
            }
        }
    }

    fn session_finished(&mut self, id: SessionId, outcome: Result<Outcome, DriveError>) {
        match &outcome {
            Ok(outcome) => log_session_info(&format!(
                "session {} finished: Ok({outcome:?})",
                id.as_u64()
            )),
            Err(error) => log_session_info(&format!(
                "session {} finished: Err({})",
                id.as_u64(),
                CauseChain(error)
            )),
        }
        let projection_end = vehicle_wait::projection_end(&outcome);
        let certificate_rejected = rejects_certificate(&outcome);
        self.emit(Event::SessionFinished { id, outcome });
        if certificate_rejected {
            self.platform.material.invalidate();
            let change = self.vehicle_certificate.rejected_by_vehicle(&self.messages);
            self.vehicle_certificate_changed(change);
        }
        let was_safe = self.is_safe_session(id);
        if !was_safe {
            self.other_apps_audio.vehicle_ended(id, &self.audio);
            self.audio.disconnect(id);
            let failure = self.vehicle_media.stop_following_device(id);
            self.emit_vehicle_media(failure);
            self.change_hosting(|apps| apps.vehicle_disconnected(id));
            self.close_templated_apps(id);
            if self.hosted_apps.attached().next().is_none() {
                self.hosted_app_identities.clear();
            }
        }
        if self
            .platform
            .active
            .as_ref()
            .is_some_and(|active| active.id == id)
            && let Some(mut active) = self.platform.active.take()
        {
            if !was_safe {
                self.notifications_session_finished(id);
            }
            self.security_session_finished();
            if let Some(retiring) = active.vehicle.retire() {
                self.push_retiring_run(retiring);
            }
            if let Some(thread) = active.thread.take()
                && thread.join().is_err()
            {
                self.emit(Event::SessionWorkerStopped(id));
            }
        }
        self.record_session_cleanup(id);
        self.wireless_session_finished(id, projection_end);
    }

    fn session_started(&mut self, mut session: ActiveSession, vehicle_name: Option<VehicleName>) {
        let (id, mode, commands) = (session.id, session.mode, session.commands.clone());
        self.emit(Event::SessionProjectionMode { id, mode });
        if let Some(mut previous) = self.platform.active.take()
            && let Some(retiring) = previous.vehicle.retire()
        {
            self.push_retiring_run(retiring);
        }
        if mode == ProjectionMode::Safe {
            log_session_info(&format!(
                "session {} started in safe mode (skipping optional subsystems)",
                id.as_u64()
            ));
            let locked = self.security_session_started(false);
            debug_assert!(!locked);
            self.platform.active = Some(session);
            return;
        }
        self.other_apps_audio.vehicle_started(id, vehicle_name);
        let binder = PlatformBinder::open()
            .inspect(|binder| self.host_windows(&mut session.vehicle, binder));
        self.host_activities(&mut session.vehicle);
        let app_access = match self.read_app_access() {
            Ok(policy) => Some(policy),
            Err(CompositionError::AppAccessUnread) => None,
            Err(error) => {
                self.emit(Event::CompositionFailed(error));
                None
            }
        };
        session.vehicle.follow_app_access(
            app_access
                .clone()
                .unwrap_or_else(|| self.current_app_access()),
        );
        let session_locked = self.security_session_started(true);
        session.vehicle.follow_session_locked(session_locked);
        let vehicle_data = session.vehicle.vehicle_data();
        self.platform.active = Some(session);
        if session_locked {
            self.show_now_playing();
        }
        self.notifications_session_started(id, app_access);
        self.host_templated_apps(id, vehicle_data);
        self.show_integrations();
        match binder {
            Ok(binder) => {
                if let Err(failure) = self.audio.connect(id, commands, &binder) {
                    self.emit(Event::HostedAudioFailed(failure));
                }
                let failures = self.vehicle_media.follow_device(id, binder.glue());
                self.emit_vehicle_media(failures);
                self.change_hosting(|apps| apps.vehicle_connected(id, binder));
            }
            Err(error) => self.emit(Event::HostedAppsFailed(HostedAppsFailure::Open(error))),
        }
    }

    fn templated_app_message(&mut self, message: TemplatedAppMessage) {
        match message {
            TemplatedAppMessage::Changed(HostedTemplatedAppChange { host, change }) => {
                self.change_hosted_templated_apps(host, change);
            }
            TemplatedAppMessage::Display { id, display } => {
                self.change_templated_apps(Some(id), |host| host.set_display(display));
            }
            TemplatedAppMessage::Interaction {
                id,
                app,
                interaction,
            } => self.change_templated_apps(Some(id), |host| host.interact(&app, &interaction)),
            TemplatedAppMessage::Open { id, app } => {
                self.change_templated_apps(Some(id), |host| host.start_new_task(&app));
            }
            TemplatedAppMessage::Shown { id, apps } => {
                self.change_templated_apps(Some(id), |host| host.show_apps(apps));
            }
            TemplatedAppMessage::MapsShown { id, changed } => {
                self.change_templated_apps(Some(id), |host| {
                    (changed.iter())
                        .flat_map(|(app, map)| host.set_map(app, *map))
                        .collect()
                });
            }
            TemplatedAppMessage::VehicleDataChanged(id) => self.follow_vehicle_data(id),
        }
    }

    fn host_templated_apps(&mut self, id: SessionId, vehicle_data: VehicleDataSubscriber) {
        if let Some(ended) = self.templated_apps.as_ref().map(TemplatedAppHosting::id) {
            self.close_templated_apps(ended);
        }
        match TemplatedAppHosting::open(id, vehicle_data, &self.messages) {
            Ok(OpenedTemplatedApps {
                hosting,
                link,
                failures,
            }) => {
                self.templated_apps = Some(hosting);
                if let Some(active) = self.platform.active_session(id) {
                    active.vehicle.host_templated_apps(link);
                }
                self.change_templated_apps(Some(id), |_| failures);
            }
            Err(error) => self.emit(Event::TemplatedAppsFailed(TemplatedAppsFailure::Open(
                error,
            ))),
        }
    }

    fn close_templated_apps(&mut self, id: SessionId) {
        let Some(hosting) = self.templated_apps.take_if(|hosting| hosting.id() == id) else {
            return;
        };
        self.emit_templated_apps(hosting.close());
    }

    fn change_hosted_templated_apps(
        &mut self,
        host: TemplatedAppsHostId,
        change: TemplatedAppChange<TemplatedAppsError>,
    ) {
        let hosting = (self.templated_apps.as_ref()).filter(|hosting| hosting.host_id() == host);
        if let Some(id) = hosting.map(TemplatedAppHosting::id) {
            self.change_templated_apps(Some(id), |hosted| hosted.apply(change));
        }
    }

    fn follow_vehicle_data(&mut self, id: SessionId) {
        let failures = (self.templated_apps.as_mut())
            .filter(|hosting| hosting.id() == id)
            .map(TemplatedAppHosting::follow_vehicle_data);
        self.emit_templated_apps(failures.unwrap_or_default());
    }

    fn change_templated_apps(
        &mut self,
        id: Option<SessionId>,
        change: impl FnOnce(
            &mut TemplatedAppHost<PlatformTemplatedApps>,
        ) -> Vec<TemplatedAppHostError<TemplatedAppsError>>,
    ) {
        let Some(hosting) =
            (self.templated_apps.as_mut()).filter(|hosting| id.is_none_or(|id| hosting.id() == id))
        else {
            return;
        };
        let failures = change(hosting.host());
        let shown = hosting.take_change();
        let hosted = hosting.id();
        self.emit_templated_apps(failures);
        if let Some(active) = self.platform.active_session(hosted) {
            active.vehicle.follow_templated_apps(shown);
        }
    }

    fn emit_templated_apps(&mut self, failures: Vec<TemplatedAppHostError<TemplatedAppsError>>) {
        for failure in failures {
            self.emit(Event::TemplatedAppsFailed(TemplatedAppsFailure::Hosting(
                failure,
            )));
        }
    }

    fn host_windows(&mut self, vehicle: &mut VehicleSession, binder: &PlatformBinder) {
        match PlatformWindows::new(binder) {
            Ok(windows) => vehicle.host_windows(windows),
            Err(error) => self.emit(Event::HostedAppsFailed(HostedAppsFailure::Windows(error))),
        }
    }

    fn host_activities(&mut self, vehicle: &mut VehicleSession) {
        match ActivityHosting::read() {
            Ok(Some(hosting)) => vehicle.host_activities(hosting),
            Ok(None) => {}
            Err(failure) => {
                self.emit(Event::HostedAppsFailed(HostedAppsFailure::Activities(
                    failure,
                )));
            }
        }
    }

    fn hosted_app_changed(&mut self, change: Change<BinderError>) {
        if let Change::PackageChanged(package) = &change {
            (self.hosted_app_identities).invalidate(&PackageName::new(package.as_str()));
        }
        self.change_hosting(|apps| apps.apply(change));
    }

    fn change_hosting(
        &mut self,
        change: impl FnOnce(&mut HostedApps<PlatformBinder>) -> Vec<HostingError<BinderError>>,
    ) {
        for failure in change(&mut self.hosted_apps) {
            self.emit(Event::HostedAppsFailed(HostedAppsFailure::Hosting(failure)));
        }
        self.audio.follow_apps(&self.hosted_apps);
        let attached =
            (self.hosted_apps.attached()).map(|(service, _)| PackageName::new(service.package()));
        let unread = (self.hosted_app_identities).read_missing(attached, read_app);
        for failure in unread {
            self.emit(Event::HostedAppsFailed(HostedAppsFailure::ReadIdentity(
                failure,
            )));
        }
        let requests = self.hosted_apps.take_window_requests();
        let text_fields = self.hosted_apps.take_text_fields();
        if let Some(active) = &mut self.platform.active {
            let identities = &self.hosted_app_identities;
            (active.vehicle).follow_hosted(&self.hosted_apps, identities, requests, text_fields);
        }
        self.show_now_playing();
    }

    pub(super) fn show_now_playing(&mut self) {
        let app_access = self.current_app_access();
        let Some(active) = &self.platform.active else {
            return;
        };
        if active.mode == ProjectionMode::Safe {
            return;
        }
        if self.security.is_session_locked() {
            for failure in self.now_playing.relay(None, active) {
                self.emit(Event::NowPlayingFailed(failure));
            }
            return;
        }
        let now_playing = &mut self.now_playing;
        let (relayed, failures) = self.vehicle_media.show(
            &self.hosted_apps,
            &self.hosted_app_identities,
            &app_access,
            |shown| now_playing.relay(shown, active),
        );
        for failure in relayed {
            self.emit(Event::NowPlayingFailed(failure));
        }
        self.emit_vehicle_media(failures);
    }

    fn record_session_cleanup(&mut self, id: SessionId) {
        match self.coordinator.session_finished(id, &mut self.platform) {
            Ok(_) => {}
            Err(error) => self.emit(Event::CompositionFailed(error)),
        }
    }
}

fn log_session_info(message: &str) {
    if let Err(error) = write_log(Priority::Info, LOG_TAG, message) {
        log_warning("cannot write session lifecycle log", &error);
    }
}

fn log_key_event_note(id: SessionId, note: KeyEventNote) {
    let (priority, message) = match note {
        KeyEventNote::InputReady => (
            Priority::Info,
            format!("session {} input key binding is ready", id.as_u64()),
        ),
        KeyEventNote::InputDisabled(reason) => (
            Priority::Warning,
            format!("session {} input channel disabled: {reason:?}", id.as_u64()),
        ),
        KeyEventNote::UnboundMediaKey {
            action,
            down: false,
        } => (
            Priority::Warning,
            format!(
                "session {} received unbound vehicle media key: {action:?}",
                id.as_u64()
            ),
        ),
        KeyEventNote::UnboundMediaKey { down: true, .. } => return,
    };
    if let Err(error) = write_log(priority, LOG_TAG, &message) {
        log_warning("cannot write vehicle key event log", &error);
    }
}

fn ask_for_notifications() -> Result<(), NotificationsAskFailure> {
    let needed = BTreeSet::from([Permission::PostNotifications]);
    let missing = librehup_aosp_permissions::missing_grants(&needed)
        .map_err(NotificationsAskFailure::Read)?;
    if missing.is_empty() {
        return Ok(());
    }
    librehup_aosp_permissions::show_permission_prompt(missing)
        .map_err(NotificationsAskFailure::Request)
}
