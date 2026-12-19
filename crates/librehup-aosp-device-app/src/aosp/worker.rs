// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::io;
use std::sync::OnceLock;
use std::sync::mpsc::{self, Receiver, RecvError, Sender};
use std::thread::{self, JoinHandle};

use jni::EnvUnowned;
use jni::objects::JObject;
use jni::sys::jboolean;
use librehup_aosp_composition::{Event, SessionAuthorization};
use librehup_aosp_host::{
    EntryError, Reply, WorkerStopped as Panicked, boundary, log_warning, worker_result,
};
use librehup_device_app::{
    Command, DeviceModel, DeviceNotificationsState, DeviceSnapshot, Fact, ManagedAppsLoader,
    SafeModeConnect, VehicleCertificateCommand,
};
use librehup_projection_api::ProjectionMode;
use librehup_screens_device::DeviceAction;
use librehup_settings_core::{
    AppAccess, AppAccessKey, AppAccessPolicy, ConnectionSecuritySettings, ManagedApp,
    NotificationSettings,
};
use librehup_wireless_transport::FailureReason;

use crate::aosp::bluetooth::{self, BluetoothAccess};
use crate::aosp::clock::AospClock;
use crate::aosp::events::{fact_of, reason_of_composition, vehicle_certificate_of};
use crate::aosp::failures;
use crate::aosp::logs;
use crate::aosp::settings;
use crate::aosp::surface;

pub(crate) type Watcher = Box<dyn FnMut(DeviceSnapshot) -> Result<(), ScreenGone> + Send>;

#[derive(Clone, Copy, Debug)]
pub(crate) struct ScreenGone;

enum Message {
    Event(Box<Event>),
    Tapped(DeviceAction),
    ManagedAppsLoaded {
        started_at_edits: u64,
        policy: Option<AppAccessPolicy>,
        apps: Option<Vec<ManagedApp>>,
    },
    Read(Reply<DeviceSnapshot>),
    ReadNotifications(Reply<DeviceNotificationsState>),
    RefreshNotificationSettings,
    SetNotificationSettings(NotificationSettings),
    OpenNotificationAccessSettings,
    Watch(Watcher),
}

struct WorkerHandle {
    device: DeviceWorker,
    thread: JoinHandle<()>,
}

static DEVICE: OnceLock<WorkerHandle> = OnceLock::new();

/// # Errors
/// Returns an error when the worker is already installed or cannot start.
pub fn install() -> Result<impl FnMut(Event) + Send + 'static, InstallError> {
    if DEVICE.get().is_some() {
        return Err(InstallError::AlreadyInstalled);
    }
    let surfaces = surface::prepare()?;
    let (messages, receiver) = mpsc::channel();
    let worker_messages = messages.clone();
    let thread = match thread::Builder::new()
        .name("device-model".to_owned())
        .spawn(move || run(&receiver, worker_messages))
    {
        Ok(thread) => thread,
        Err(error) => {
            surfaces.abort();
            return Err(InstallError::Start(error));
        }
    };
    let events = DeviceWorker(messages.clone());
    if let Err(error) = surfaces.commit() {
        drop(messages);
        drop(events);
        join_aborted(
            thread,
            "the aborted device screen worker did not stop cleanly",
            "device-model",
        );
        return Err(error);
    }
    if let Err(handle) = DEVICE.set(WorkerHandle {
        device: DeviceWorker(messages),
        thread,
    }) {
        drop(events);
        drop(handle.device);
        join_aborted(
            handle.thread,
            "the aborted device screen worker did not stop cleanly",
            "device-model",
        );
        return Err(InstallError::AlreadyInstalled);
    }
    Ok(move |event| events.post(Message::Event(Box::new(event))))
}

#[derive(Debug)]
pub(crate) struct ThreadPanicked(pub(crate) &'static str);

impl Display for ThreadPanicked {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "the {} thread panicked", self.0)
    }
}

impl StdError for ThreadPanicked {}

pub(crate) fn join_aborted(thread: JoinHandle<()>, message: &str, name: &'static str) {
    if thread.join().is_err() {
        log_warning(message, &ThreadPanicked(name));
    }
}

#[derive(Clone)]
pub(crate) struct DeviceWorker(Sender<Message>);

impl DeviceWorker {
    pub(crate) fn installed() -> Result<Self, NotInstalled> {
        DEVICE
            .get()
            .map(|worker| worker.device.clone())
            .ok_or(NotInstalled)
    }

    pub(crate) fn tap(&self, action: DeviceAction) {
        self.post(Message::Tapped(action));
    }

    pub(crate) fn snapshot(&self) -> Result<DeviceSnapshot, WorkerStopped> {
        librehup_aosp_host::ask(|message| self.post(message), Message::Read)
            .map_err(|RecvError| WorkerStopped)
    }

    pub(crate) fn watch(&self, watcher: Watcher) {
        self.post(Message::Watch(watcher));
    }

    pub(crate) fn notifications(&self) -> Result<DeviceNotificationsState, WorkerStopped> {
        librehup_aosp_host::ask(|message| self.post(message), Message::ReadNotifications)
            .map_err(|RecvError| WorkerStopped)
    }

    fn post(&self, message: Message) {
        let _process_wide_worker_never_stops = self.0.send(message);
    }
}

/// # Errors
/// Returns an error before `install` has run or when the device worker stopped.
pub fn notifications_state() -> Result<DeviceNotificationsState, DeviceWorkerError> {
    DeviceWorker::installed()
        .map_err(|NotInstalled| DeviceWorkerError::NotInstalled)?
        .notifications()
        .map_err(|WorkerStopped| DeviceWorkerError::WorkerStopped)
}

/// # Errors
/// Returns an error before `install` has run.
pub fn refresh_notification_settings() -> Result<(), DeviceWorkerError> {
    DeviceWorker::installed()
        .map_err(|NotInstalled| DeviceWorkerError::NotInstalled)?
        .post(Message::RefreshNotificationSettings);
    Ok(())
}

/// # Errors
/// Returns an error before `install` has run.
pub fn set_notification_settings(settings: NotificationSettings) -> Result<(), DeviceWorkerError> {
    DeviceWorker::installed()
        .map_err(|NotInstalled| DeviceWorkerError::NotInstalled)?
        .post(Message::SetNotificationSettings(settings));
    Ok(())
}

/// # Errors
/// Returns an error before `install` has run.
pub fn open_notification_access_settings() -> Result<(), DeviceWorkerError> {
    DeviceWorker::installed()
        .map_err(|NotInstalled| DeviceWorkerError::NotInstalled)?
        .post(Message::OpenNotificationAccessSettings);
    Ok(())
}

fn run(messages: &Receiver<Message>, sender: Sender<Message>) {
    let mut device = Device {
        model: DeviceModel::new(AospClock),
        watchers: Vec::new(),
        published: 0,
        sender,
        managed_apps_loader: ManagedAppsLoader::default(),
        app_access_edits: 0,
        security_settings_edits: 0,
    };
    for message in messages {
        device.handle(message);
    }
}

struct Device {
    model: DeviceModel<AospClock>,
    watchers: Vec<Watcher>,
    published: u64,
    sender: Sender<Message>,
    managed_apps_loader: ManagedAppsLoader,
    app_access_edits: u64,
    security_settings_edits: u64,
}

impl Device {
    fn handle(&mut self, message: Message) {
        match message {
            Message::Event(event) => {
                failures::record(&event);
                if let Event::SessionAuthorizationChanged(authorization) = &*event {
                    let armed = matches!(
                        authorization,
                        SessionAuthorization::Unlocked { relock_armed: true }
                    );
                    if let Err(error) = settings::set_relock_armed(armed) {
                        failures::record_java("cannot update auto re-lock state", &error);
                    }
                }
                if matches!(*event, Event::AppAccessChanged(_)) {
                    self.app_access_edits = self.app_access_edits.wrapping_add(1);
                }
                let stale_security_echo = matches!(*event, Event::SecuritySettingsChanged(_))
                    && self.security_settings_edits > 0;
                if stale_security_echo {
                    self.security_settings_edits -= 1;
                }
                let command = if stale_security_echo {
                    None
                } else {
                    fact_of(*event).and_then(|fact| self.model.apply(fact))
                };
                self.follow(command);
            }
            Message::Tapped(action) => {
                let command = self.model.act(action);
                self.follow(command);
            }
            Message::ManagedAppsLoaded {
                started_at_edits,
                policy,
                apps,
            } => {
                self.managed_apps_loader.finish();
                let fact = if started_at_edits == self.app_access_edits {
                    Fact::AppAccessLoaded { policy, apps }
                } else {
                    Fact::ManagedAppsListed(apps)
                };
                let command = self.model.apply(fact);
                self.follow(command);
            }
            Message::Read(reply) => reply.send(self.model.snapshot()),
            Message::ReadNotifications(reply) => reply.send(self.model.notifications()),
            Message::RefreshNotificationSettings => {
                let command = self.model.refresh_notification_settings();
                self.follow(Some(command));
            }
            Message::SetNotificationSettings(settings) => {
                let command = self.model.set_notification_settings(settings);
                self.follow(command);
            }
            Message::OpenNotificationAccessSettings => {
                if let Err(error) = librehup_aosp_composition::open_notification_access_settings() {
                    failures::record_java(
                        "cannot open notification listener access settings",
                        &error,
                    );
                }
            }
            Message::Watch(mut watcher) => {
                if watcher(self.model.snapshot()).is_ok() {
                    self.watchers.push(watcher);
                }
            }
        }
        if self.model.revision() != self.published {
            self.publish();
        }
    }

    fn follow(&mut self, mut command: Option<Command>) {
        while let Some(next) = command.take() {
            command = match next {
                Command::LoadManagedApps => {
                    self.start_load_managed_apps();
                    None
                }
                Command::SetAppAccess { key, access } => {
                    self.app_access_edits = self.app_access_edits.wrapping_add(1);
                    self.model.apply(execute_set_app_access(key, access))
                }
                Command::SetLockAllApps(lock_all) => {
                    self.app_access_edits = self.app_access_edits.wrapping_add(1);
                    self.model.apply(execute_set_lock_all_apps(lock_all))
                }
                Command::SetSecuritySettings(settings) => {
                    let fact = execute_set_security_settings(settings);
                    if matches!(fact, Fact::SecuritySettingsChanged(_)) {
                        self.security_settings_edits = self.security_settings_edits.wrapping_add(1);
                    }
                    self.model.apply(fact)
                }
                other => execute(other).and_then(|fact| self.model.apply(fact)),
            };
        }
    }

    fn start_load_managed_apps(&mut self) {
        let sender = self.sender.clone();
        let started_at_edits = self.app_access_edits;
        if let Err(error) = self.managed_apps_loader.request(
            || {
                worker_result(load_managed_apps_in_background).unwrap_or_else(|Panicked| {
                    log_warning(
                        "the managed apps loader panicked while listing launcher apps",
                        &ThreadPanicked("device-managed-apps"),
                    );
                    (None, None)
                })
            },
            move |(policy, apps)| {
                drop(sender.send(Message::ManagedAppsLoaded {
                    started_at_edits,
                    policy,
                    apps,
                }));
            },
        ) {
            log_warning("cannot start background listing of launcher apps", &error);
            let policy = read_app_access_policy();
            let follow_up = self
                .model
                .apply(Fact::AppAccessLoaded { policy, apps: None });
            self.follow(follow_up);
        }
    }

    fn publish(&mut self) {
        self.published = self.model.revision();
        let snapshot = self.model.snapshot();
        self.watchers
            .retain_mut(|watcher| watcher(snapshot.clone()).is_ok());
    }
}

fn execute(command: Command) -> Option<Fact> {
    match command {
        Command::ListPairedVehicles => Some(execute_list_paired_vehicles()),
        Command::ReadNearbyDevices => execute_read_nearby_devices(),
        Command::AskForNearbyDevices => Some(execute_ask_for_nearby_devices()),
        Command::Connect(vehicle) => Some(execute_connect(vehicle)),
        Command::Consent(session) => librehup_aosp_composition::consent(session)
            .err()
            .map(|_| Fact::SessionFailed(session)),
        Command::Stop => Some(match librehup_aosp_composition::stop() {
            Ok(()) => Fact::Stopped,
            Err(error) => Fact::RequestFailed(reason_of_composition(&error)),
        }),
        Command::OpenBluetoothSettings => settings::open_bluetooth_settings()
            .err()
            .map(|_| Fact::RequestFailed(FailureReason::BluetoothUnavailable)),
        Command::OpenAppSettings => settings::open_app_settings()
            .err()
            .map(|_| Fact::RequestFailed(FailureReason::PermissionMissing)),
        Command::OpenVpnSettings => settings::open_vpn_settings().err().map(|error| {
            failures::record_java("cannot open the VPN settings", &error);
            Fact::RequestFailed(FailureReason::ConnectionFailed)
        }),
        Command::OpenSettings => {
            if let Err(error) = surface::open_settings() {
                log_warning("cannot open settings", &error);
            }
            None
        }
        Command::OpenUsb => librehup_aosp_composition::open_usb_vehicle()
            .err()
            .map(|error| {
                failures::record_java("cannot open the vehicle on the USB cable", &error);
                Fact::RequestFailed(reason_of_composition(&error))
            }),
        Command::VehicleCertificate(command) => execute_vehicle_certificate(command),
        Command::RequestUsbApproval => {
            librehup_usb_transport::request_approval()
                .err()
                .map(|error| {
                    failures::record_java("cannot ask for the approval of the USB vehicle", &error);
                    Fact::RequestFailed(FailureReason::ConnectionFailed)
                })
        }
        Command::ConfirmUsbVehicle(identity) => {
            librehup_aosp_composition::confirm_usb_vehicle(identity)
                .err()
                .map(|error| {
                    failures::record_java("cannot confirm the attached USB vehicle", &error);
                    Fact::RequestFailed(reason_of_composition(&error))
                })
        }
        Command::DismissUsbVehicle => {
            librehup_aosp_composition::dismiss_usb_vehicle();
            None
        }
        Command::ShareLogs => {
            if let Err(error) = logs::share_saved_logs() {
                failures::record_java("cannot share saved logs", &error);
            }
            None
        }
        Command::ConnectInSafeMode(target) => execute_connect_in_safe_mode(target),
        Command::DisarmSafeMode => execute_disarm_safe_mode(),
        Command::ExitSafeMode => execute_exit_safe_mode(),
        Command::LoadManagedApps
        | Command::SetAppAccess { .. }
        | Command::SetLockAllApps(_)
        | Command::SetSecuritySettings(_) => None,
        Command::LoadSecuritySettings => Some(execute_load_security_settings()),
        Command::LoadNotificationSettings => Some(execute_load_notification_settings()),
        Command::SetNotificationSettings(settings) => {
            Some(execute_set_notification_settings(settings))
        }
    }
}

fn execute_list_paired_vehicles() -> Fact {
    match bluetooth::paired_vehicles() {
        Ok(BluetoothAccess::Ready(vehicles)) => Fact::VehiclesListed(vehicles),
        Ok(BluetoothAccess::Unreachable(reason)) => Fact::RequestFailed(reason),
        Ok(BluetoothAccess::NearbyDevicesNeeded(refusal)) => Fact::NearbyDevicesNeeded {
            refusal,
            vehicle: None,
        },
        Err(error) => {
            failures::record_listing(&error);
            Fact::RequestFailed(FailureReason::ConnectionFailed)
        }
    }
}

fn execute_read_nearby_devices() -> Option<Fact> {
    match librehup_aosp_composition::read_nearby_devices() {
        Ok(grant) => Some(Fact::NearbyDevicesRead(grant)),
        Err(error) => {
            failures::record_java(
                "cannot read whether the system allows Nearby devices",
                &error,
            );
            None
        }
    }
}

fn execute_ask_for_nearby_devices() -> Fact {
    match librehup_aosp_composition::ask_for_nearby_devices() {
        Ok(grant) => Fact::NearbyDevicesAnswered(grant),
        Err(error) => {
            failures::record_java(
                "cannot ask whether the system allows Nearby devices",
                &error,
            );
            Fact::RequestFailed(FailureReason::PermissionMissing)
        }
    }
}

fn execute_connect(vehicle: librehup_wireless_transport::PairedVehicle) -> Fact {
    match bluetooth::check_wireless_ready() {
        Ok(BluetoothAccess::Ready(())) => {
            match librehup_aosp_composition::connect_wireless(vehicle.clone()) {
                Ok(()) => Fact::ConnectStarted(vehicle),
                Err(error) => Fact::RequestFailed(reason_of_composition(&error)),
            }
        }
        Ok(BluetoothAccess::Unreachable(reason)) => Fact::RequestFailed(reason),
        Ok(BluetoothAccess::NearbyDevicesNeeded(refusal)) => Fact::NearbyDevicesNeeded {
            refusal,
            vehicle: Some(vehicle),
        },
        Err(error) => {
            failures::record_java("cannot check whether Bluetooth is ready", &error);
            Fact::RequestFailed(FailureReason::ConnectionFailed)
        }
    }
}

fn execute_connect_in_safe_mode(target: SafeModeConnect) -> Option<Fact> {
    if let Err(error) = librehup_aosp_composition::arm_safe_mode() {
        failures::record_java("cannot enable safe mode for the next connection", &error);
        return Some(Fact::RequestFailed(reason_of_composition(&error)));
    }
    match target {
        SafeModeConnect::ArmOnly => None,
        SafeModeConnect::OpenUsb => execute(Command::OpenUsb),
        SafeModeConnect::ConnectWireless(vehicle) => execute(Command::Connect(vehicle)),
        SafeModeConnect::ListPairedVehicles => execute(Command::ListPairedVehicles),
    }
}

fn execute_disarm_safe_mode() -> Option<Fact> {
    if let Err(error) = librehup_aosp_composition::disarm_safe_mode() {
        failures::record_java("cannot disarm one-shot safe mode", &error);
    }
    None
}

fn execute_exit_safe_mode() -> Option<Fact> {
    if let Err(error) = librehup_aosp_composition::set_projection_mode(ProjectionMode::Normal) {
        failures::record_java("cannot exit safe mode override", &error);
    }
    None
}

fn execute_load_notification_settings() -> Fact {
    let settings = match librehup_aosp_composition::notification_settings() {
        Ok(settings) => Some(settings),
        Err(error) => {
            failures::record_java("cannot read saved notification settings", &error);
            None
        }
    };
    let access = match librehup_aosp_composition::notification_access_status() {
        Ok(access) => Some(access),
        Err(error) => {
            failures::record_java("cannot check car notification access status", &error);
            None
        }
    };
    Fact::NotificationSettingsLoaded { settings, access }
}

fn execute_set_notification_settings(settings: NotificationSettings) -> Fact {
    match librehup_aosp_composition::set_notification_settings(settings) {
        Ok(settings) => Fact::NotificationSettingsChanged(settings),
        Err(error) => {
            failures::record_java("cannot save notification settings", &error);
            Fact::NotificationSettingsSaveFailed(None)
        }
    }
}

fn load_managed_apps_in_background() -> (Option<AppAccessPolicy>, Option<Vec<ManagedApp>>) {
    let apps = match librehup_aosp_composition::list_managed_apps() {
        Ok(apps) => Some(apps),
        Err(error) => {
            failures::record_java("cannot list installed launcher apps", &error);
            None
        }
    };
    let policy = read_app_access_policy();
    (policy, apps)
}

fn read_app_access_policy() -> Option<AppAccessPolicy> {
    match librehup_aosp_composition::app_access_policy() {
        Ok(policy) => Some(policy),
        Err(error) => {
            failures::record_java("cannot read saved app access rules", &error);
            None
        }
    }
}

fn execute_set_app_access(key: AppAccessKey, access: AppAccess) -> Fact {
    match librehup_aosp_composition::set_app_access(key, access) {
        Ok(policy) => Fact::AppAccessChanged(policy),
        Err(error) => {
            failures::record_java("cannot save app access rule", &error);
            Fact::AppAccessSaveFailed(None)
        }
    }
}

fn execute_set_lock_all_apps(lock_all: bool) -> Fact {
    match librehup_aosp_composition::set_app_access_lock_all(lock_all) {
        Ok(policy) => Fact::AppAccessChanged(policy),
        Err(error) => {
            failures::record_java("cannot save lock all apps setting", &error);
            Fact::AppAccessSaveFailed(None)
        }
    }
}

fn execute_load_security_settings() -> Fact {
    match librehup_aosp_composition::read_security_settings() {
        Ok(settings) => Fact::SecuritySettingsLoaded(Some(settings)),
        Err(error) => {
            failures::record_java("cannot read saved connection security settings", &error);
            Fact::SecuritySettingsLoaded(None)
        }
    }
}

fn execute_set_security_settings(settings: ConnectionSecuritySettings) -> Fact {
    match librehup_aosp_composition::set_security_settings(settings) {
        Ok(settings) => Fact::SecuritySettingsChanged(settings),
        Err(error) => {
            failures::record_java("cannot save connection security settings", &error);
            Fact::SecuritySettingsSaveFailed(None)
        }
    }
}

fn execute_vehicle_certificate(command: VehicleCertificateCommand) -> Option<Fact> {
    let (what, done) = match command {
        VehicleCertificateCommand::Read => {
            return match librehup_aosp_composition::vehicle_certificate_status() {
                Ok(status) => Some(Fact::VehicleCertificateChanged(vehicle_certificate_of(
                    status,
                ))),
                Err(error) => {
                    failures::record_java("cannot read the vehicle certificate", &error);
                    None
                }
            };
        }
        VehicleCertificateCommand::Allow => (
            "cannot allow the vehicle certificate download",
            librehup_aosp_composition::allow_vehicle_certificate_download(),
        ),
        VehicleCertificateCommand::CheckForUpdate => (
            "cannot check for a newer vehicle certificate",
            librehup_aosp_composition::check_vehicle_certificate_update(),
        ),
        VehicleCertificateCommand::RevokeConsent => (
            "cannot revoke the vehicle certificate permission",
            librehup_aosp_composition::revoke_vehicle_certificate_consent(),
        ),
        VehicleCertificateCommand::Remove => (
            "cannot remove the vehicle certificate",
            librehup_aosp_composition::remove_vehicle_certificate(),
        ),
    };
    if let Err(error) = done {
        failures::record_java(what, &error);
    }
    None
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceWorkerError {
    NotInstalled,
    WorkerStopped,
}

impl Display for DeviceWorkerError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::NotInstalled => "the device screen worker is not installed",
            Self::WorkerStopped => "the device screen worker stopped",
        })
    }
}

impl StdError for DeviceWorkerError {}

#[derive(Clone, Copy, Debug)]
pub(crate) struct WorkerStopped;

impl Display for WorkerStopped {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("the device screen worker stopped")
    }
}

impl StdError for WorkerStopped {}

#[derive(Clone, Copy, Debug)]
pub(crate) struct NotInstalled;

impl Display for NotInstalled {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("the device screen worker is not installed")
    }
}

impl StdError for NotInstalled {}

#[derive(Debug)]
pub enum InstallError {
    AlreadyInstalled,
    Start(io::Error),
    StartSurface(io::Error),
}

impl Display for InstallError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::AlreadyInstalled => "the device screen worker is already installed",
            Self::Start(_) => "cannot start the device screen worker",
            Self::StartSurface(_) => "cannot start the device screen surface worker",
        })
    }
}

impl StdError for InstallError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::AlreadyInstalled => None,
            Self::Start(error) | Self::StartSurface(error) => Some(error),
        }
    }
}

// SAFETY: The JVM binds `external fun setSafeMode(enabled: Boolean)` of NativeEntry.kt only to an
// exported symbol with this JNI name, so the entry has no safe form. Its (JNIEnv, jobject,
// jboolean) -> void parameters match that declaration, and the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_setSafeMode")]
pub extern "system" fn set_safe_mode(mut env: EnvUnowned<'_>, _: JObject<'_>, enabled: jboolean) {
    boundary(&mut env, |_env| {
        let mode = if enabled {
            ProjectionMode::Safe
        } else {
            ProjectionMode::Normal
        };
        librehup_aosp_composition::set_projection_mode(mode).map_err(EntryError::Process)
    });
}
