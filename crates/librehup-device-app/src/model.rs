// SPDX-License-Identifier: GPL-3.0-only
use std::cmp::Ordering;

use librehup_permissions::{Grant, Refusal};
use librehup_projection_api::{ProjectionMode, SessionId, VehicleDisplay, VehicleScreen};
use librehup_screens_device::{
    AppAccessStatus, AutomaticStart, Connecting, Connection, ConnectionStart, DeviceAction,
    IdleSurroundings, ManagedAppsState, NearbyDevicesAsk, SafeModeStatus, SecuritySettingsStatus,
    UsbApproval, VehicleCertificate,
};
use librehup_settings_core::{
    AppAccess, AppAccessKey, AppAccessPolicy, ConnectionSecuritySettings, ManagedApp,
    NotificationAccessStatus, NotificationSettings, TimeOfDay,
};
use librehup_usb_transport::{UsbCable, UsbVehicleIdentity, VehicleApproval};
use librehup_wireless_transport::{FailureReason, PairedVehicle, VehicleName, WirelessStage};
use librehup_wireless_wait::{LiveStatus, WaitEnd, WaitRefusal, WaitShown};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    ListPairedVehicles,
    ReadNearbyDevices,
    AskForNearbyDevices,
    Connect(PairedVehicle),
    Consent(SessionId),
    Stop,
    OpenBluetoothSettings,
    OpenAppSettings,
    OpenVpnSettings,
    OpenSettings,
    OpenUsb,
    RequestUsbApproval,
    ConfirmUsbVehicle(UsbVehicleIdentity),
    DismissUsbVehicle,
    VehicleCertificate(VehicleCertificateCommand),
    ShareLogs,
    ConnectInSafeMode(SafeModeConnect),
    DisarmSafeMode,
    ExitSafeMode,
    LoadManagedApps,
    SetAppAccess {
        key: AppAccessKey,
        access: AppAccess,
    },
    SetLockAllApps(bool),
    LoadSecuritySettings,
    SetSecuritySettings(ConnectionSecuritySettings),
    LoadNotificationSettings,
    SetNotificationSettings(NotificationSettings),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SafeModeConnect {
    ArmOnly,
    OpenUsb,
    ConnectWireless(PairedVehicle),
    ListPairedVehicles,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VehicleCertificateCommand {
    Read,
    Allow,
    CheckForUpdate,
    RevokeConsent,
    Remove,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fact {
    VehiclesListed(Vec<PairedVehicle>),
    BondsChanged,
    RememberedVehicle(PairedVehicle),
    LiveStatusChanged(LiveStatus),
    RequestFailed(FailureReason),
    ConnectStarted(PairedVehicle),
    WaitShown {
        vehicle: PairedVehicle,
        shown: Option<WaitShown>,
    },
    WaitEnded(WaitEnd),
    WirelessConnected {
        vehicle: PairedVehicle,
        session: SessionId,
    },
    UsbCable(UsbCable),
    UsbVehicleConfirmationNeeded(UsbVehicleIdentity),
    UsbVehicleConfirmationCleared,
    LauncherResumed,
    NearbyDevicesNeeded {
        refusal: Refusal,
        vehicle: Option<PairedVehicle>,
    },
    NearbyDevicesRead(Grant),
    NearbyDevicesAnswered(Grant),
    StreamAttached {
        session: SessionId,
        connecting: Connecting,
    },
    VehicleReached(SessionId),
    VehicleDisplayChanged {
        session: SessionId,
        display: VehicleDisplay,
    },
    VehicleScreenReported {
        session: SessionId,
        screen: VehicleScreen,
    },
    SessionEnded(SessionId),
    SessionFailed(SessionId),
    Stopped,
    VehicleCertificateChanged(VehicleCertificate),
    AppAccessChanged(AppAccessPolicy),
    AppAccessLoadFailed,
    AppAccessSaveFailed(Option<AppAccessPolicy>),
    AppAccessLoaded {
        policy: Option<AppAccessPolicy>,
        apps: Option<Vec<ManagedApp>>,
    },
    ManagedAppsListed(Option<Vec<ManagedApp>>),
    SecuritySettingsChanged(ConnectionSecuritySettings),
    SecuritySettingsLoadFailed,
    SecuritySettingsSaveFailed(Option<ConnectionSecuritySettings>),
    SecuritySettingsLoaded(Option<ConnectionSecuritySettings>),
    NotificationSettingsChanged(NotificationSettings),
    NotificationSettingsLoadFailed,
    NotificationSettingsSaveFailed(Option<NotificationSettings>),
    NotificationAccessChanged(NotificationAccessStatus),
    NotificationSettingsLoaded {
        settings: Option<NotificationSettings>,
        access: Option<NotificationAccessStatus>,
    },
    ProjectionModeChanged(ProjectionMode),
    SessionProjectionMode {
        session: SessionId,
        mode: ProjectionMode,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NotificationSettingsStatus {
    #[default]
    Ready,
    LoadFailed,
    SaveFailed,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DeviceNotificationsState {
    pub settings: NotificationSettings,
    pub access: NotificationAccessStatus,
    pub status: NotificationSettingsStatus,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceSnapshot {
    pub connection: Connection,
    pub live_status: LiveStatus,
    pub app_access: AppAccessPolicy,
    pub managed_apps: ManagedAppsState,
    pub app_access_status: AppAccessStatus,
    pub security_settings: ConnectionSecuritySettings,
    pub security_settings_status: SecuritySettingsStatus,
    pub safe_mode: SafeModeStatus,
}

pub trait LocalClock {
    type Error;

    /// # Errors
    /// Returns an error when the clock of the device cannot be read.
    fn time_of_day(&self) -> Result<TimeOfDay, Self::Error>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Operation {
    Wait,
    Session(SessionId),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum AfterNearbyDevices {
    ListPairedVehicles,
    Connect(PairedVehicle),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Shown {
    NotConnected,
    UsbApproval(UsbApproval),
    UsbConfirmation(UsbVehicleIdentity),
    NearbyDevices {
        ask: NearbyDevicesAsk,
        then: AfterNearbyDevices,
    },
    VehicleCertificate,
    ChoosingVehicle(Vec<PairedVehicle>),
    Connecting {
        connecting: Connecting,
        operation: Operation,
    },
    Connected {
        start: ConnectionStart,
        session: SessionId,
        since: Option<TimeOfDay>,
        display: VehicleDisplay,
        screen: Option<VehicleScreen>,
    },
    Failed {
        reason: FailureReason,
        stage: Option<WirelessStage>,
    },
}

pub struct DeviceModel<C> {
    shown: Shown,
    pending_usb_confirmation: Option<UsbVehicleIdentity>,
    surroundings: IdleSurroundings,
    live_status: LiveStatus,
    confirmed_app_access: AppAccessPolicy,
    app_access: AppAccessPolicy,
    managed_apps: ManagedAppsState,
    app_access_status: AppAccessStatus,
    confirmed_security_settings: ConnectionSecuritySettings,
    security_settings: ConnectionSecuritySettings,
    security_settings_status: SecuritySettingsStatus,
    confirmed_notifications: NotificationSettings,
    notifications: NotificationSettings,
    notification_access: NotificationAccessStatus,
    notification_settings_status: NotificationSettingsStatus,
    projection_mode: ProjectionMode,
    session_projection_mode: Option<(SessionId, ProjectionMode)>,
    safe_mode_armed: bool,
    revision: u64,
    clock: C,
}

impl<C: LocalClock> DeviceModel<C> {
    #[must_use]
    pub fn new(clock: C) -> Self {
        Self {
            shown: Shown::NotConnected,
            pending_usb_confirmation: None,
            surroundings: IdleSurroundings {
                usb: UsbCable::Detached,
                automatic_start: AutomaticStart::Available,
                vehicle_certificate: VehicleCertificate::Needed {
                    updates_allowed: false,
                    rejected_by_vehicle: false,
                },
                remembered_vehicle: None,
            },
            live_status: LiveStatus::INITIAL,
            confirmed_app_access: AppAccessPolicy::new(),
            app_access: AppAccessPolicy::new(),
            managed_apps: ManagedAppsState::Loading,
            app_access_status: AppAccessStatus::Ready,
            confirmed_security_settings: ConnectionSecuritySettings::default(),
            security_settings: ConnectionSecuritySettings::default(),
            security_settings_status: SecuritySettingsStatus::Ready,
            confirmed_notifications: NotificationSettings::default(),
            notifications: NotificationSettings::default(),
            notification_access: NotificationAccessStatus::Disabled,
            notification_settings_status: NotificationSettingsStatus::Ready,
            projection_mode: ProjectionMode::Normal,
            session_projection_mode: None,
            safe_mode_armed: false,
            revision: 0,
            clock,
        }
    }

    #[must_use]
    pub fn snapshot(&self) -> DeviceSnapshot {
        DeviceSnapshot {
            connection: self.connection(),
            live_status: self.live_status.clone(),
            app_access: self.app_access.clone(),
            managed_apps: self.managed_apps.clone(),
            app_access_status: self.app_access_status,
            security_settings: self.security_settings,
            security_settings_status: self.security_settings_status,
            safe_mode: self.safe_mode_status(),
        }
    }

    const fn safe_mode_status(&self) -> SafeModeStatus {
        if matches!(self.projection_mode, ProjectionMode::Safe) {
            SafeModeStatus::Override
        } else if matches!(
            self.session_projection_mode,
            Some((_, ProjectionMode::Safe))
        ) {
            SafeModeStatus::ActiveSession
        } else {
            SafeModeStatus::Off
        }
    }

    #[must_use]
    pub const fn notifications(&self) -> DeviceNotificationsState {
        DeviceNotificationsState {
            settings: self.notifications,
            access: self.notification_access,
            status: self.notification_settings_status,
        }
    }

    pub fn refresh_notification_settings(&mut self) -> Command {
        if self.notification_settings_status == NotificationSettingsStatus::SaveFailed {
            self.notification_settings_status = NotificationSettingsStatus::Ready;
            self.revision = self.revision.wrapping_add(1);
        }
        Command::LoadNotificationSettings
    }

    pub fn set_notification_settings(&mut self, settings: NotificationSettings) -> Option<Command> {
        if self.notification_settings_status == NotificationSettingsStatus::LoadFailed {
            return None;
        }
        if self.notifications != settings
            || self.notification_settings_status == NotificationSettingsStatus::SaveFailed
        {
            self.notifications = settings;
            if !settings.enabled {
                self.notification_access = NotificationAccessStatus::Disabled;
            }
            self.notification_settings_status = NotificationSettingsStatus::Ready;
            self.revision = self.revision.wrapping_add(1);
        }
        Some(Command::SetNotificationSettings(settings))
    }

    #[must_use]
    pub fn connection(&self) -> Connection {
        match &self.shown {
            Shown::NotConnected => Connection::NotConnected(self.surroundings.clone()),
            Shown::UsbApproval(approval) => Connection::UsbApproval(*approval),
            Shown::UsbConfirmation(identity) => Connection::UsbConfirmation {
                label: identity.display_label().map(str::to_owned),
            },
            Shown::NearbyDevices { ask, .. } => Connection::NearbyDevices(*ask),
            Shown::VehicleCertificate => {
                Connection::VehicleCertificate(self.surroundings.vehicle_certificate.clone())
            }
            Shown::ChoosingVehicle(vehicles) => Connection::ChoosingVehicle {
                vehicles: vehicles.clone(),
            },
            Shown::Connecting { connecting, .. } => Connection::Connecting(connecting.clone()),
            Shown::Connected {
                start,
                since,
                display,
                screen,
                ..
            } => Connection::Connected {
                start: start.clone(),
                since: *since,
                display: *display,
                screen: *screen,
            },
            Shown::Failed { reason, stage } => Connection::Failed {
                reason: *reason,
                stage: *stage,
                remembered_vehicle: self.surroundings.remembered_vehicle.clone(),
            },
        }
    }

    #[must_use]
    pub const fn revision(&self) -> u64 {
        self.revision
    }

    pub fn act(&mut self, action: DeviceAction) -> Option<Command> {
        match (&self.shown, action) {
            (
                Shown::NotConnected | Shown::UsbApproval(_) | Shown::Failed { .. },
                DeviceAction::ConnectWirelessly,
            ) => self
                .surroundings
                .remembered_vehicle
                .clone()
                .map_or(Some(Command::ListPairedVehicles), |vehicle| {
                    Some(Command::Connect(vehicle))
                }),
            (Shown::NotConnected | Shown::Failed { .. }, DeviceAction::ChooseAnotherVehicle)
            | (Shown::ChoosingVehicle(_), DeviceAction::RefreshVehicles) => {
                Some(Command::ListPairedVehicles)
            }
            (Shown::ChoosingVehicle(vehicles), DeviceAction::ChooseVehicle(address)) => vehicles
                .iter()
                .find(|vehicle| vehicle.address == address)
                .cloned()
                .map(Command::Connect),
            (
                Shown::NearbyDevices {
                    ask: NearbyDevicesAsk::Explained | NearbyDevicesAsk::RefusedOnce,
                    ..
                },
                DeviceAction::AskForNearbyDevices,
            ) => Some(Command::AskForNearbyDevices),
            (Shown::NotConnected | Shown::Failed { .. }, DeviceAction::OpenVehicleCertificate) => {
                self.show(Shown::VehicleCertificate);
                Some(Command::VehicleCertificate(VehicleCertificateCommand::Read))
            }
            (
                Shown::VehicleCertificate,
                DeviceAction::AllowVehicleCertificate
                | DeviceAction::AllowVehicleCertificateUpdates
                | DeviceAction::DownloadVehicleCertificate,
            ) => Some(Command::VehicleCertificate(
                VehicleCertificateCommand::Allow,
            )),
            (Shown::VehicleCertificate, DeviceAction::DeclineVehicleCertificate) => {
                self.show(Shown::NotConnected);
                Some(Command::VehicleCertificate(
                    VehicleCertificateCommand::RevokeConsent,
                ))
            }
            (
                Shown::VehicleCertificate,
                DeviceAction::CheckVehicleCertificateUpdate | DeviceAction::RetryVehicleCertificate,
            ) => Some(Command::VehicleCertificate(
                VehicleCertificateCommand::CheckForUpdate,
            )),
            (Shown::VehicleCertificate, DeviceAction::RevokeVehicleCertificateConsent) => Some(
                Command::VehicleCertificate(VehicleCertificateCommand::RevokeConsent),
            ),
            (Shown::VehicleCertificate, DeviceAction::RemoveVehicleCertificate) => Some(
                Command::VehicleCertificate(VehicleCertificateCommand::Remove),
            ),
            (Shown::ChoosingVehicle(_) | Shown::VehicleCertificate, DeviceAction::GoBack)
            | (Shown::UsbApproval(_), DeviceAction::SkipUsbApproval)
            | (Shown::NearbyDevices { .. }, DeviceAction::SkipNearbyDevices) => {
                self.show(Shown::NotConnected);
                std::mem::replace(&mut self.safe_mode_armed, false)
                    .then_some(Command::DisarmSafeMode)
            }
            (Shown::UsbApproval(UsbApproval::Explained), DeviceAction::ContinueUsbApproval)
            | (Shown::UsbApproval(UsbApproval::Refused), DeviceAction::ConnectOverUsb) => {
                Some(Command::RequestUsbApproval)
            }
            (Shown::UsbConfirmation(identity), DeviceAction::ConfirmUsbVehicle) => {
                let identity = identity.clone();
                self.confirm_usb_vehicle(identity)
            }
            (Shown::UsbConfirmation(_), DeviceAction::DismissUsbVehicle) => {
                self.show(Shown::NotConnected);
                Some(Command::DismissUsbVehicle)
            }
            (Shown::NotConnected | Shown::Failed { .. }, DeviceAction::ConnectOverUsb) => {
                self.connect_over_usb()
            }
            (Shown::Connecting { .. } | Shown::Connected { .. }, DeviceAction::StopConnection) => {
                self.safe_mode_armed = false;
                Some(Command::Stop)
            }
            (Shown::NotConnected | Shown::Failed { .. }, DeviceAction::ConnectInSafeMode)
                if self.projection_mode == ProjectionMode::Normal =>
            {
                self.safe_mode_armed = true;
                Some(self.connect_in_safe_mode())
            }
            (_, action) => self.act_global(action),
        }
    }

    fn act_global(&mut self, action: DeviceAction) -> Option<Command> {
        match action {
            DeviceAction::OpenBluetoothSettings => Some(Command::OpenBluetoothSettings),
            DeviceAction::OpenAppSettings => Some(Command::OpenAppSettings),
            DeviceAction::OpenVpnSettings => Some(Command::OpenVpnSettings),
            DeviceAction::OpenSettings => Some(Command::OpenSettings),
            DeviceAction::ShareLogs => Some(Command::ShareLogs),
            DeviceAction::ExitSafeMode if self.projection_mode == ProjectionMode::Safe => {
                Some(Command::ExitSafeMode)
            }
            DeviceAction::RefreshSecuritySettings => Some(self.refresh_security_settings()),
            DeviceAction::SetRequireUnlock(enabled) => self.set_require_unlock(enabled),
            DeviceAction::SetRelockWhenSetDown(enabled) => self.set_relock_when_set_down(enabled),
            DeviceAction::SetLockAllApps(enabled) => self.set_lock_all_apps(enabled),
            DeviceAction::RefreshManagedApps => Some(self.refresh_managed_apps()),
            DeviceAction::SetAppAccess { key, access } => self.set_app_access(key, access),
            _ => None,
        }
    }

    fn connect_over_usb(&mut self) -> Option<Command> {
        match self.surroundings.usb {
            UsbCable::Vehicle(VehicleApproval::Granted) => Some(Command::OpenUsb),
            UsbCable::Vehicle(VehicleApproval::Needed | VehicleApproval::Refused) => {
                self.show(Shown::UsbApproval(UsbApproval::Explained));
                None
            }
            UsbCable::Detached | UsbCable::HostOnly => None,
        }
    }

    fn confirm_usb_vehicle(&mut self, identity: UsbVehicleIdentity) -> Option<Command> {
        match self.surroundings.usb {
            UsbCable::Vehicle(VehicleApproval::Granted) => {
                self.show(Shown::NotConnected);
                Some(Command::ConfirmUsbVehicle(identity))
            }
            UsbCable::Vehicle(VehicleApproval::Needed | VehicleApproval::Refused) => {
                self.show(Shown::UsbApproval(UsbApproval::Explained));
                Some(Command::ConfirmUsbVehicle(identity))
            }
            UsbCable::Detached | UsbCable::HostOnly => {
                self.show(Shown::NotConnected);
                None
            }
        }
    }

    fn connect_in_safe_mode(&mut self) -> Command {
        let target = match self.surroundings.usb {
            UsbCable::Vehicle(VehicleApproval::Granted) => SafeModeConnect::OpenUsb,
            UsbCable::Vehicle(VehicleApproval::Needed | VehicleApproval::Refused) => {
                self.show(Shown::UsbApproval(UsbApproval::Explained));
                SafeModeConnect::ArmOnly
            }
            UsbCable::Detached | UsbCable::HostOnly => {
                self.surroundings.remembered_vehicle.clone().map_or(
                    SafeModeConnect::ListPairedVehicles,
                    SafeModeConnect::ConnectWireless,
                )
            }
        };
        Command::ConnectInSafeMode(target)
    }

    fn refresh_managed_apps(&mut self) -> Command {
        let mut changed = false;
        if self.app_access_status == AppAccessStatus::SaveFailed {
            self.app_access_status = AppAccessStatus::Ready;
            changed = true;
        }
        if matches!(self.managed_apps, ManagedAppsState::Failed) {
            self.managed_apps = ManagedAppsState::Loading;
            changed = true;
        }
        if changed {
            self.revision = self.revision.wrapping_add(1);
        }
        Command::LoadManagedApps
    }

    fn set_app_access(&mut self, key: AppAccessKey, access: AppAccess) -> Option<Command> {
        if self.app_access_status == AppAccessStatus::LoadFailed {
            return None;
        }
        let updated = self.app_access.with(key.clone(), access);
        if updated != self.app_access || self.app_access_status == AppAccessStatus::SaveFailed {
            self.app_access = updated;
            self.app_access_status = AppAccessStatus::Ready;
            self.revision = self.revision.wrapping_add(1);
        }
        Some(Command::SetAppAccess { key, access })
    }

    fn set_lock_all_apps(&mut self, lock_all: bool) -> Option<Command> {
        if self.app_access_status == AppAccessStatus::LoadFailed {
            return None;
        }
        let updated = self.app_access.with_lock_all(lock_all);
        if updated != self.app_access || self.app_access_status == AppAccessStatus::SaveFailed {
            self.app_access = updated;
            self.app_access_status = AppAccessStatus::Ready;
            self.revision = self.revision.wrapping_add(1);
        }
        Some(Command::SetLockAllApps(lock_all))
    }

    fn refresh_security_settings(&mut self) -> Command {
        if self.security_settings_status == SecuritySettingsStatus::SaveFailed {
            self.security_settings_status = SecuritySettingsStatus::Ready;
            self.revision = self.revision.wrapping_add(1);
        }
        Command::LoadSecuritySettings
    }

    fn set_require_unlock(&mut self, enabled: bool) -> Option<Command> {
        if self.security_settings_status == SecuritySettingsStatus::LoadFailed {
            return None;
        }
        let updated = self.security_settings.with_require_unlock(enabled);
        if updated != self.security_settings
            || self.security_settings_status == SecuritySettingsStatus::SaveFailed
        {
            self.security_settings = updated;
            self.security_settings_status = SecuritySettingsStatus::Ready;
            self.revision = self.revision.wrapping_add(1);
        }
        Some(Command::SetSecuritySettings(updated))
    }

    fn set_relock_when_set_down(&mut self, enabled: bool) -> Option<Command> {
        if self.security_settings_status == SecuritySettingsStatus::LoadFailed
            || !self.security_settings.require_unlock
        {
            return None;
        }
        let updated = self.security_settings.with_relock_when_set_down(enabled);
        if updated != self.security_settings
            || self.security_settings_status == SecuritySettingsStatus::SaveFailed
        {
            self.security_settings = updated;
            self.security_settings_status = SecuritySettingsStatus::Ready;
            self.revision = self.revision.wrapping_add(1);
        }
        Some(Command::SetSecuritySettings(updated))
    }

    pub fn apply(&mut self, fact: Fact) -> Option<Command> {
        let mut command = match &fact {
            Fact::StreamAttached { session, .. } if self.is_idle() => {
                self.safe_mode_armed = false;
                Some(Command::Consent(*session))
            }
            Fact::WirelessConnected { .. } if self.is_idle() => {
                self.safe_mode_armed = false;
                None
            }
            Fact::BondsChanged if matches!(self.shown, Shown::ChoosingVehicle(_)) => {
                Some(Command::ListPairedVehicles)
            }
            Fact::LauncherResumed => Some(Command::ReadNearbyDevices),
            Fact::NearbyDevicesRead(Grant::Granted)
            | Fact::NearbyDevicesAnswered(Grant::Granted) => match &self.shown {
                Shown::NearbyDevices { then, .. } => Some(match then {
                    AfterNearbyDevices::ListPairedVehicles => Command::ListPairedVehicles,
                    AfterNearbyDevices::Connect(vehicle) => Command::Connect(vehicle.clone()),
                }),
                _ => None,
            },
            _ => None,
        };
        if self.safe_mode_armed && self.disarms_safe_mode(&fact) {
            self.safe_mode_armed = false;
            if command.is_none() {
                command = Some(Command::DisarmSafeMode);
            }
        }
        let surroundings = self.surroundings.clone();
        let metadata_changed = self.apply_metadata(&fact);
        self.update_pending_usb_confirmation(&fact);
        let next = self.next(fact);
        if surroundings != self.surroundings || metadata_changed {
            self.revision = self.revision.wrapping_add(1);
        }
        if let Some(next) = next {
            self.show(next);
        }
        command
    }

    fn apply_metadata(&mut self, fact: &Fact) -> bool {
        match fact {
            Fact::UsbCable(usb) => {
                self.surroundings.usb = *usb;
                false
            }
            Fact::RememberedVehicle(vehicle) => {
                self.surroundings.remembered_vehicle = Some(vehicle.clone());
                false
            }
            Fact::LiveStatusChanged(status) => {
                if &self.live_status == status {
                    false
                } else {
                    self.live_status = status.clone();
                    true
                }
            }
            Fact::ProjectionModeChanged(mode) => {
                if *mode == ProjectionMode::Normal {
                    self.safe_mode_armed = false;
                }
                let before = self.safe_mode_status();
                self.projection_mode = *mode;
                self.safe_mode_status() != before
            }
            Fact::SessionProjectionMode { session, mode } => {
                let before = self.safe_mode_status();
                self.session_projection_mode = Some((*session, *mode));
                self.safe_mode_status() != before
            }
            Fact::SessionEnded(session) | Fact::SessionFailed(session) => {
                let before = self.safe_mode_status();
                if self
                    .session_projection_mode
                    .is_some_and(|(active, _)| active == *session)
                {
                    self.session_projection_mode = None;
                }
                self.safe_mode_status() != before
            }
            Fact::Stopped => {
                let before = self.safe_mode_status();
                self.session_projection_mode = None;
                self.safe_mode_status() != before
            }
            Fact::VehicleCertificateChanged(certificate) => {
                self.surroundings.vehicle_certificate = certificate.clone();
                false
            }
            Fact::NearbyDevicesNeeded { refusal, .. } => {
                self.surroundings.automatic_start = automatic_start_with(Grant::from(*refusal));
                false
            }
            Fact::NearbyDevicesRead(grant) | Fact::NearbyDevicesAnswered(grant) => {
                self.surroundings.automatic_start = automatic_start_with(*grant);
                false
            }
            _ => {
                self.apply_app_access(fact)
                    | self.apply_security_settings(fact)
                    | self.apply_notifications(fact)
            }
        }
    }

    fn update_pending_usb_confirmation(&mut self, fact: &Fact) {
        match fact {
            Fact::UsbCable(UsbCable::Detached | UsbCable::HostOnly)
            | Fact::UsbVehicleConfirmationCleared => {
                self.pending_usb_confirmation = None;
            }
            Fact::UsbVehicleConfirmationNeeded(identity) => match self.shown {
                Shown::ChoosingVehicle(_)
                | Shown::VehicleCertificate
                | Shown::NearbyDevices { .. }
                | Shown::UsbApproval(_) => {
                    self.pending_usb_confirmation = Some(identity.clone());
                }
                Shown::NotConnected | Shown::Failed { .. } | Shown::UsbConfirmation(_) => {
                    self.pending_usb_confirmation = None;
                }
                Shown::Connecting { .. } | Shown::Connected { .. } => {}
            },
            _ => {}
        }
    }

    fn disarms_safe_mode(&self, fact: &Fact) -> bool {
        match fact {
            Fact::RequestFailed(_)
            | Fact::WaitEnded(_)
            | Fact::SessionFailed(_)
            | Fact::Stopped
            | Fact::WaitShown {
                shown: None | Some(WaitShown::ListeningAfterFailure { .. }),
                ..
            } => true,
            Fact::UsbCable(UsbCable::Detached | UsbCable::HostOnly) => {
                matches!(self.shown, Shown::UsbApproval(_))
            }
            _ => false,
        }
    }

    fn apply_app_access(&mut self, fact: &Fact) -> bool {
        let mut changed = false;
        match fact {
            Fact::AppAccessChanged(policy) => {
                self.confirmed_app_access.clone_from(policy);
                if &self.app_access != policy || self.app_access_status != AppAccessStatus::Ready {
                    self.app_access.clone_from(policy);
                    self.app_access_status = AppAccessStatus::Ready;
                    changed = true;
                }
            }
            Fact::AppAccessLoadFailed => {
                if self.app_access_status != AppAccessStatus::LoadFailed {
                    self.app_access_status = AppAccessStatus::LoadFailed;
                    changed = true;
                }
            }
            Fact::AppAccessSaveFailed(reverted) => {
                if let Some(policy) = reverted {
                    self.confirmed_app_access.clone_from(policy);
                }
                let next_status = if self.app_access_status == AppAccessStatus::LoadFailed {
                    AppAccessStatus::LoadFailed
                } else {
                    AppAccessStatus::SaveFailed
                };
                if self.app_access != self.confirmed_app_access
                    || self.app_access_status != next_status
                {
                    self.app_access.clone_from(&self.confirmed_app_access);
                    self.app_access_status = next_status;
                    changed = true;
                }
            }
            Fact::AppAccessLoaded { policy, apps } => {
                match policy {
                    Some(policy) => {
                        self.confirmed_app_access.clone_from(policy);
                        if &self.app_access != policy
                            || self.app_access_status != AppAccessStatus::Ready
                        {
                            self.app_access.clone_from(policy);
                            self.app_access_status = AppAccessStatus::Ready;
                            changed = true;
                        }
                    }
                    None => {
                        if self.app_access_status != AppAccessStatus::LoadFailed {
                            self.app_access_status = AppAccessStatus::LoadFailed;
                            changed = true;
                        }
                    }
                }
                let next_apps = match apps {
                    Some(apps) => ManagedAppsState::Loaded(apps.clone()),
                    None => ManagedAppsState::Failed,
                };
                if self.managed_apps != next_apps {
                    self.managed_apps = next_apps;
                    changed = true;
                }
            }
            Fact::ManagedAppsListed(apps) => {
                let next_apps = match apps {
                    Some(apps) => ManagedAppsState::Loaded(apps.clone()),
                    None => ManagedAppsState::Failed,
                };
                if self.managed_apps != next_apps {
                    self.managed_apps = next_apps;
                    changed = true;
                }
            }
            _ => {}
        }
        changed
    }

    fn apply_security_settings(&mut self, fact: &Fact) -> bool {
        let mut changed = false;
        match *fact {
            Fact::SecuritySettingsChanged(settings)
            | Fact::SecuritySettingsLoaded(Some(settings)) => {
                self.confirmed_security_settings = settings;
                if self.security_settings != settings
                    || self.security_settings_status != SecuritySettingsStatus::Ready
                {
                    self.security_settings = settings;
                    self.security_settings_status = SecuritySettingsStatus::Ready;
                    changed = true;
                }
            }
            Fact::SecuritySettingsLoadFailed | Fact::SecuritySettingsLoaded(None) => {
                self.confirmed_security_settings = ConnectionSecuritySettings::FAIL_CLOSED;
                if self.security_settings != ConnectionSecuritySettings::FAIL_CLOSED
                    || self.security_settings_status != SecuritySettingsStatus::LoadFailed
                {
                    self.security_settings = ConnectionSecuritySettings::FAIL_CLOSED;
                    self.security_settings_status = SecuritySettingsStatus::LoadFailed;
                    changed = true;
                }
            }
            Fact::SecuritySettingsSaveFailed(reported) => {
                let baseline = reported.unwrap_or(self.confirmed_security_settings);
                let next_settings = baseline.strictest(self.security_settings);
                self.confirmed_security_settings = next_settings;
                let next_status =
                    if self.security_settings_status == SecuritySettingsStatus::LoadFailed {
                        SecuritySettingsStatus::LoadFailed
                    } else {
                        SecuritySettingsStatus::SaveFailed
                    };
                if self.security_settings != next_settings
                    || self.security_settings_status != next_status
                {
                    self.security_settings = next_settings;
                    self.security_settings_status = next_status;
                    changed = true;
                }
            }
            _ => {}
        }
        changed
    }

    fn apply_notifications(&mut self, fact: &Fact) -> bool {
        let mut changed = false;
        match *fact {
            Fact::NotificationSettingsChanged(settings) => {
                self.confirmed_notifications = settings;
                if self.notifications != settings
                    || self.notification_settings_status != NotificationSettingsStatus::Ready
                {
                    self.notifications = settings;
                    self.notification_settings_status = NotificationSettingsStatus::Ready;
                    changed = true;
                }
                if !settings.enabled
                    && self.notification_access != NotificationAccessStatus::Disabled
                {
                    self.notification_access = NotificationAccessStatus::Disabled;
                    changed = true;
                }
            }
            Fact::NotificationSettingsLoadFailed => {
                if self.notification_settings_status != NotificationSettingsStatus::LoadFailed {
                    self.notification_settings_status = NotificationSettingsStatus::LoadFailed;
                    changed = true;
                }
            }
            Fact::NotificationSettingsSaveFailed(reported) => {
                let baseline = reported.unwrap_or(self.confirmed_notifications);
                let next_settings = baseline.strictest(self.notifications);
                self.confirmed_notifications = next_settings;
                let next_status = if self.notification_settings_status
                    == NotificationSettingsStatus::LoadFailed
                {
                    NotificationSettingsStatus::LoadFailed
                } else {
                    NotificationSettingsStatus::SaveFailed
                };
                if self.notifications != next_settings
                    || self.notification_settings_status != next_status
                {
                    self.notifications = next_settings;
                    self.notification_settings_status = next_status;
                    changed = true;
                }
                if !self.notifications.enabled
                    && self.notification_access != NotificationAccessStatus::Disabled
                {
                    self.notification_access = NotificationAccessStatus::Disabled;
                    changed = true;
                }
            }
            Fact::NotificationAccessChanged(access) => {
                if self.notification_access != access {
                    self.notification_access = access;
                    changed = true;
                }
            }
            Fact::NotificationSettingsLoaded { settings, access } => {
                match settings {
                    Some(settings) => {
                        self.confirmed_notifications = settings;
                        if self.notifications != settings
                            || self.notification_settings_status
                                != NotificationSettingsStatus::Ready
                        {
                            self.notifications = settings;
                            self.notification_settings_status = NotificationSettingsStatus::Ready;
                            changed = true;
                        }
                    }
                    None => {
                        if self.notification_settings_status
                            != NotificationSettingsStatus::LoadFailed
                        {
                            self.notification_settings_status =
                                NotificationSettingsStatus::LoadFailed;
                            changed = true;
                        }
                    }
                }
                if let Some(access) = access
                    && self.notification_access != access
                {
                    self.notification_access = access;
                    changed = true;
                }
            }
            _ => {}
        }
        changed
    }

    fn next(&self, fact: Fact) -> Option<Shown> {
        match (&self.shown, fact) {
            (_, Fact::VehiclesListed(mut vehicles)) if self.is_idle() => {
                vehicles.sort_by(listing_order);
                Some(Shown::ChoosingVehicle(vehicles))
            }
            (_, Fact::RequestFailed(reason)) => Some(Shown::Failed {
                reason,
                stage: self.stage(),
            }),
            (_, Fact::NearbyDevicesNeeded { refusal, vehicle }) if self.is_idle() => {
                let then = vehicle.map_or(
                    AfterNearbyDevices::ListPairedVehicles,
                    AfterNearbyDevices::Connect,
                );
                Some(Shown::NearbyDevices {
                    ask: ask_after_read(refusal),
                    then,
                })
            }
            (Shown::NearbyDevices { then, .. }, Fact::NearbyDevicesAnswered(grant)) => {
                ask_after_answer(grant).map(|ask| Shown::NearbyDevices {
                    ask,
                    then: then.clone(),
                })
            }
            (_, Fact::ConnectStarted(vehicle)) if self.is_idle() => {
                Some(waiting(vehicle, WirelessStage::Bluetooth))
            }
            (Shown::UsbApproval(_), Fact::UsbCable(usb)) => next_while_approving(usb),
            (
                Shown::NotConnected | Shown::Failed { .. } | Shown::UsbConfirmation(_),
                Fact::UsbVehicleConfirmationNeeded(identity),
            ) => Some(Shown::UsbConfirmation(identity)),
            (
                Shown::UsbConfirmation(_),
                Fact::UsbVehicleConfirmationCleared
                | Fact::UsbCable(UsbCable::Detached | UsbCable::HostOnly),
            ) => Some(Shown::NotConnected),
            (Shown::NotConnected, Fact::UsbCable(UsbCable::Vehicle(VehicleApproval::Refused))) => {
                Some(Shown::UsbApproval(UsbApproval::Refused))
            }
            (_, Fact::WaitShown { vehicle, shown }) => self.next_while_waiting(vehicle, shown),
            (_, Fact::WaitEnded(end)) => self.next_after_wait(end),
            (
                _,
                Fact::StreamAttached {
                    session,
                    connecting,
                },
            ) if self.is_idle() => Some(Shown::Connecting {
                connecting,
                operation: Operation::Session(session),
            }),
            (_, Fact::WirelessConnected { vehicle, session }) if self.is_idle() => {
                Some(Shown::Connecting {
                    connecting: Connecting::wireless(vehicle, WirelessStage::Projection),
                    operation: Operation::Session(session),
                })
            }
            (
                Shown::Connecting {
                    connecting,
                    operation,
                },
                fact,
            ) => self.next_while_connecting(connecting, *operation, fact),
            (Shown::Connected { session, .. }, fact) => self.next_while_connected(*session, &fact),
            _ => None,
        }
    }

    fn next_while_waiting(
        &self,
        vehicle: PairedVehicle,
        shown: Option<WaitShown>,
    ) -> Option<Shown> {
        let follows_the_wait = matches!(
            self.shown,
            Shown::NotConnected
                | Shown::Failed { .. }
                | Shown::Connecting {
                    operation: Operation::Wait,
                    ..
                }
        );
        if !follows_the_wait {
            return None;
        }
        match shown? {
            WaitShown::Listening => match self.shown {
                Shown::Failed {
                    reason: FailureReason::BluetoothOff | FailureReason::PermissionMissing,
                    ..
                } => Some(Shown::NotConnected),
                Shown::Failed { .. } => None,
                _ => Some(Shown::NotConnected),
            },
            WaitShown::ListeningAfterFailure { reason, stage } => Some(Shown::Failed {
                reason,
                stage: stage.or_else(|| self.stage()),
            }),
            WaitShown::Connecting(stage) => Some(waiting(vehicle, stage)),
            WaitShown::Projecting => None,
        }
    }

    fn next_after_wait(&self, end: WaitEnd) -> Option<Shown> {
        let waiting = matches!(
            self.shown,
            Shown::Connecting {
                operation: Operation::Wait,
                ..
            }
        );
        let reason = match end {
            WaitEnd::NeedsPerson(reason) | WaitEnd::Failed(reason) => Some(reason),
            WaitEnd::BluetoothOff => Some(FailureReason::BluetoothOff),
            WaitEnd::Refused(WaitRefusal::NearbyDevicesNotAllowed) => {
                Some(FailureReason::PermissionMissing)
            }
            WaitEnd::Refused(WaitRefusal::ServiceNotStarted) => {
                Some(FailureReason::ConnectionFailed)
            }
            WaitEnd::VehicleGone
            | WaitEnd::StoppedByUser
            | WaitEnd::Refused(
                WaitRefusal::AnotherConnectionActive | WaitRefusal::BackgroundStartNotAllowed,
            ) => None,
        };
        match reason {
            Some(reason)
                if waiting || matches!(self.shown, Shown::NotConnected | Shown::Failed { .. }) =>
            {
                Some(Shown::Failed {
                    reason,
                    stage: self.stage(),
                })
            }
            None if waiting => Some(Shown::NotConnected),
            Some(_) | None => None,
        }
    }

    fn next_while_connecting(
        &self,
        connecting: &Connecting,
        operation: Operation,
        fact: Fact,
    ) -> Option<Shown> {
        let failed = |reason| Shown::Failed {
            reason,
            stage: Some(connecting.stage()),
        };
        match (operation, fact) {
            (Operation::Wait, Fact::WirelessConnected { vehicle, session }) => {
                Some(Shown::Connecting {
                    connecting: Connecting::wireless(vehicle, connecting.stage()),
                    operation: Operation::Session(session),
                })
            }
            (Operation::Session(shown), Fact::VehicleReached(session)) if session == shown => {
                Some(Shown::Connected {
                    start: connecting.start().clone(),
                    session,
                    since: self.clock.time_of_day().ok(),
                    display: VehicleDisplay::Device,
                    screen: None,
                })
            }
            (
                Operation::Session(shown),
                Fact::SessionEnded(session) | Fact::SessionFailed(session),
            ) if session == shown => Some(failed(FailureReason::ConnectionFailed)),
            (_, Fact::Stopped) => Some(Shown::NotConnected),
            _ => None,
        }
    }

    fn next_while_connected(&self, shown: SessionId, fact: &Fact) -> Option<Shown> {
        let Shown::Connected {
            start,
            since,
            display,
            screen,
            ..
        } = &self.shown
        else {
            return None;
        };
        let connected = |display, screen| Shown::Connected {
            start: start.clone(),
            session: shown,
            since: *since,
            display,
            screen,
        };
        match *fact {
            Fact::VehicleDisplayChanged { session, display } if session == shown => {
                Some(connected(display, *screen))
            }
            Fact::VehicleScreenReported { session, screen } if session == shown => {
                Some(connected(*display, Some(screen)))
            }
            Fact::SessionEnded(session) if session == shown => Some(Shown::NotConnected),
            Fact::SessionFailed(session) if session == shown => Some(Shown::Failed {
                reason: FailureReason::ConnectionFailed,
                stage: None,
            }),
            Fact::Stopped => Some(Shown::NotConnected),
            _ => None,
        }
    }

    const fn is_idle(&self) -> bool {
        matches!(
            self.shown,
            Shown::NotConnected
                | Shown::UsbApproval(_)
                | Shown::UsbConfirmation(_)
                | Shown::NearbyDevices { .. }
                | Shown::VehicleCertificate
                | Shown::ChoosingVehicle(_)
                | Shown::Failed { .. }
        )
    }

    fn stage(&self) -> Option<WirelessStage> {
        match &self.shown {
            Shown::Connecting { connecting, .. } => Some(connecting.stage()),
            Shown::NotConnected
            | Shown::UsbApproval(_)
            | Shown::UsbConfirmation(_)
            | Shown::NearbyDevices { .. }
            | Shown::VehicleCertificate
            | Shown::ChoosingVehicle(_)
            | Shown::Connected { .. }
            | Shown::Failed { .. } => None,
        }
    }

    fn show(&mut self, next: Shown) {
        let next = match next {
            Shown::NotConnected | Shown::Failed { .. } => {
                match self.pending_usb_confirmation.take() {
                    Some(identity) => Shown::UsbConfirmation(identity),
                    None => next,
                }
            }
            Shown::Connecting { .. } | Shown::Connected { .. } => {
                self.pending_usb_confirmation = None;
                next
            }
            other => other,
        };
        if next != self.shown {
            self.shown = next;
            self.revision = self.revision.wrapping_add(1);
        }
    }
}

fn waiting(vehicle: PairedVehicle, stage: WirelessStage) -> Shown {
    Shown::Connecting {
        connecting: Connecting::wireless(vehicle, stage),
        operation: Operation::Wait,
    }
}

const fn automatic_start_with(grant: Grant) -> AutomaticStart {
    match grant {
        Grant::Granted => AutomaticStart::Available,
        Grant::Denied | Grant::DeniedNoLongerAsked => AutomaticStart::NeedsNearbyDevices,
    }
}

const fn ask_after_read(refusal: Refusal) -> NearbyDevicesAsk {
    match refusal {
        Refusal::Denied => NearbyDevicesAsk::Explained,
        Refusal::NoLongerAsked => NearbyDevicesAsk::NoLongerAsked,
    }
}

const fn ask_after_answer(grant: Grant) -> Option<NearbyDevicesAsk> {
    match grant {
        Grant::Granted => None,
        Grant::Denied => Some(NearbyDevicesAsk::RefusedOnce),
        Grant::DeniedNoLongerAsked => Some(NearbyDevicesAsk::NoLongerAsked),
    }
}

const fn next_while_approving(usb: UsbCable) -> Option<Shown> {
    match usb {
        UsbCable::Vehicle(VehicleApproval::Refused) => {
            Some(Shown::UsbApproval(UsbApproval::Refused))
        }
        UsbCable::Vehicle(VehicleApproval::Needed) => None,
        UsbCable::Vehicle(VehicleApproval::Granted) | UsbCable::Detached | UsbCable::HostOnly => {
            Some(Shown::NotConnected)
        }
    }
}

fn listing_order(first: &PairedVehicle, second: &PairedVehicle) -> Ordering {
    fn name(vehicle: &PairedVehicle) -> &str {
        vehicle.name.as_ref().map_or("", VehicleName::as_str)
    }
    name(first)
        .cmp(name(second))
        .then_with(|| first.address.as_str().cmp(second.address.as_str()))
}

#[cfg(test)]
mod tests;
