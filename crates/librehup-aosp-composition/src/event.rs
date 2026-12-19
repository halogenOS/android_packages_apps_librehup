// SPDX-License-Identifier: GPL-3.0-only
use std::convert::Infallible;
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::io;
use std::num::TryFromIntError;
use std::sync::mpsc::RecvError;
use std::time::Duration;

use lavashell_core::frame::FrameIntervalIsZero;
use lavashell_core::prelude::NumberError;
use lavashell_core::view::ComponentFailure;
use librehup_aap_driver::{DriverEvent, Outcome};
use librehup_aap_media::VideoCodec;
use librehup_aap_session::ConfigError;
use librehup_aosp_host::{AlreadyRegistered, ApplicationError, EntryError};
use librehup_aosp_hosted_apps::{BinderError, WindowCallError};
use librehup_aosp_permissions::RequestError;
use librehup_aosp_screen::{
    ClockError, FactsError, ScreenRunError, ThemedIconsReadError, WindowRunError,
};
use librehup_aosp_service::ForegroundError;
use librehup_aosp_templated_app_host::{MapStreamError, MapSurfaceError};
use librehup_aosp_wireless::WirelessError;
use librehup_aosppriv_hosted_activities::{ActivityCallError, ActivityWindowsError};
use librehup_card_surfaces::{FenceWaiterError, WindowStreamError, WindowSurfaceError};
use librehup_hosted_apps::{HostingError, OpenAppRefusal};
use librehup_hosted_windows::HostedWindowError;
use librehup_ndk_encoder::{CodecDiscoveryError, EncoderError, RefusedKey};
use librehup_notifications::{NotificationAccessStatus, NotificationSettings, VehicleNotification};
use librehup_projection_api::{
    EventError, OpenError, PixelSize, ProjectionMode, SessionId, Transport,
};
use librehup_screens_templated_apps::TemplatedAppScreensError;
use librehup_screens_vehicle::{ShellApp, VehicleScreenError};
use librehup_settings_core::{AppAccessPolicy, ConnectionSecuritySettings, LayoutError};
use librehup_shell_model::{HostedApp, ProviderId, ShellWindow, WindowError};
use librehup_usb_transport::{
    AccessorySplitError, OpenError as AccessoryOpenError, UsbCable, UsbVehicleIdentity,
};
use librehup_vehicle_apps::AppBuildError;
use librehup_vehicle_video::{StreamError, TimelineExhausted, Unstartable};
use librehup_wireless_transport::{PairedVehicle, SocketBufferError};
use librehup_wireless_wait::{LiveStatus, WaitEnd, WaitShown};

use crate::coordinator::ConsentError;
use crate::inbox::WorkerStopped;
use crate::remembered_vehicle_file::RememberedVehicleError;
use crate::storage::StorageError;
use crate::vehicle_certificate::VehicleCertificateStatus;
use crate::vehicle_host::VehicleTouchError;
use crate::vehicle_services::{CommandFailure, DriveError, Failure};
use crate::{
    ActivityHostingFailure, AppAccessFailure, CardsOnHomeFailure, HomeAppsFailure,
    HostedAudioFailure, IntegrationsFailure, ManagedAppsError, MaterialError,
    NotificationSettingsFailure, NotificationsFailure, NowPlayingFailure, PlaybackCaptureFailure,
    ReceiverBenchFailure, RememberedUsbVehiclesFailure, SecuritySettingsFailure,
    SessionAuthorization, SettingsFailure, SpeedEstimateFailure, TemplatedAppsFailure,
    VehicleMediaFailure,
};

pub enum Event {
    LauncherResumed,
    PermissionRequestFailed(NotificationsAskFailure),
    AccessorySubscriptionFailed(EntryError<Infallible>),
    AccessoryOpenFailed(AccessoryOpenError),
    UsbCable(UsbCable),
    UsbVehicleConfirmationNeeded(UsbVehicleIdentity),
    UsbVehicleConfirmationCleared,
    RememberedUsbVehiclesFailed(RememberedUsbVehiclesFailure),
    BondsChanged,
    RememberedVehicle(PairedVehicle),
    LiveStatusChanged(LiveStatus),
    WaitShown {
        vehicle: PairedVehicle,
        shown: Option<WaitShown>,
    },
    WaitEnded {
        vehicle: PairedVehicle,
        end: WaitEnd,
    },
    WaitFailed(WaitFailure),
    WirelessConnected {
        vehicle: PairedVehicle,
        id: SessionId,
    },
    ServiceFailed(ServiceFailure),
    MaterialFailed(MaterialError),
    CompositionFailed(CompositionError),
    AwaitingConsent {
        id: SessionId,
        transport: Transport,
    },
    SessionStartFailed {
        id: SessionId,
        transport: Transport,
        error: SessionStartError,
    },
    Session {
        id: SessionId,
        event: DriverEvent,
    },
    SessionFinished {
        id: SessionId,
        outcome: Result<Outcome, DriveError>,
    },
    SessionWorkerStopped(SessionId),
    OperationBusy(Transport),
    VehicleVideoFailed {
        id: SessionId,
        error: VehicleVideoError,
    },
    VehicleScreenFailed {
        id: SessionId,
        failure: VehicleScreenFailure,
    },
    HostedAppsFailed(HostedAppsFailure),
    HostedAudioFailed(HostedAudioFailure),
    PlaybackCaptureFailed(PlaybackCaptureFailure),
    NowPlayingFailed(NowPlayingFailure),
    VehicleMediaFailed(VehicleMediaFailure),
    TemplatedAppsFailed(TemplatedAppsFailure),
    ReceiverBench(ReceiverBenchReport),
    CardsOnHomeFailed(CardsOnHomeFailure),
    HomeAppsFailed(HomeAppsFailure),
    SettingsFailed(SettingsFailure),
    IntegrationsFailed(IntegrationsFailure),
    AppAccessFailed(AppAccessFailure),
    AppAccessSaveFailed {
        failure: AppAccessFailure,
        policy: AppAccessPolicy,
    },
    AppAccessChanged(AppAccessPolicy),
    SecuritySettingsChanged(ConnectionSecuritySettings),
    SecuritySettingsFailed(SecuritySettingsFailure),
    SecuritySettingsSaveFailed {
        failure: SecuritySettingsFailure,
        settings: ConnectionSecuritySettings,
    },
    SessionAuthorizationChanged(SessionAuthorization),
    NotificationSettingsChanged(NotificationSettings),
    NotificationSettingsFailed(NotificationSettingsFailure),
    NotificationSettingsSaveFailed {
        failure: NotificationSettingsFailure,
        settings: NotificationSettings,
    },
    NotificationAccessChanged(NotificationAccessStatus),
    NotificationsChanged(Vec<VehicleNotification>),
    NotificationsFailed(NotificationsFailure),
    VehicleCertificateChanged(VehicleCertificateStatus),
    ProjectionModeChanged(ProjectionMode),
    SessionProjectionMode {
        id: SessionId,
        mode: ProjectionMode,
    },
}

pub enum ReceiverBenchReport {
    Rejected { uid: u32 },
    Failed(ReceiverBenchFailure),
}

#[derive(Debug)]
pub enum ServiceFailure {
    ReadLanguage(ApplicationError<FactsError>),
    Request(EntryError<ForegroundError>),
    Start(ForegroundError),
    StartAnswerStopped(RecvError),
    Stop(EntryError<ForegroundError>),
}

#[derive(Debug)]
pub enum HostedAppsFailure {
    Open(ApplicationError<jni::errors::Error>),
    Windows(ApplicationError<jni::errors::Error>),
    Hosting(HostingError<BinderError>),
    Activities(ActivityHostingFailure),
    ReadIdentity(ApplicationError<jni::errors::Error>),
    OpenFullScreen {
        app: ProviderId,
        refusal: OpenAppRefusal,
    },
}

#[derive(Debug)]
pub enum WaitFailure {
    LocateMemory(StorageError),
    ReadMemory(RememberedVehicleError),
    SaveMemory(RememberedVehicleError),
    PathRunsExhausted,
    StartPath(EntryError<WirelessError>),
    StopPath(EntryError<WirelessError>),
    CloseListenServers(EntryError<WirelessError>),
    FinishPath(EntryError<WirelessError>),
    PathWorkerStopped,
}

#[derive(Debug)]
pub enum NotificationsAskFailure {
    Read(RequestError),
    Request(EntryError<RequestError>),
}

#[derive(Debug)]
pub enum SessionStartError {
    Material(MaterialError),
    Configuration(ConfigError),
    CodecDiscovery(CodecDiscoveryError),
    Open(OpenError),
    Consent(EventError),
    Session(Failure),
    AccessorySplit(AccessorySplitError),
    Stream(io::Error),
    Buffer(SocketBufferError),
    Spawn(io::Error),
}

#[derive(Debug)]
pub enum CompositionError {
    NotInstalled,
    WorkerStopped,
    SessionIdsExhausted,
    PermissionQuery(librehup_aosp_permissions::RequestError),
    Consent(ConsentError),
    SessionNotActive(SessionId),
    SessionStart(SessionId),
    Command(CommandFailure),
    Service(ServiceFailure),
    LocateAppAccess(StorageError),
    AppAccessUnread,
    StartAppAccessSaving(io::Error),
    AppAccessSave(AppAccessFailure),
    LocateSecuritySettings(StorageError),
    SecuritySettingsUnread,
    StartSecuritySettingsSaving(io::Error),
    SecuritySettingsSave(SecuritySettingsFailure),
    StartManagedAppsListing(io::Error),
    ListManagedApps(ManagedAppsError),
    LocateNotificationSettings(StorageError),
    NotificationSettingsUnread,
    StartNotificationSettingsSaving(io::Error),
    NotificationSettingsSave(NotificationSettingsFailure),
    Notifications(NotificationsFailure),
    LocateRememberedUsbVehicles(StorageError),
    OpenUsb(ApplicationError<jni::errors::Error>),
}

#[derive(Debug)]
pub enum InstallError {
    AlreadyInstalled,
    Observer(AlreadyRegistered),
    NoPageSize,
    Start(io::Error),
    StartAudio(io::Error),
    StartCovers(io::Error),
}

impl Display for ServiceFailure {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ReadLanguage(_) => {
                formatter.write_str("cannot read the language of the connection notification")
            }
            Self::Request(_) => formatter.write_str("cannot request the foreground service"),
            Self::Start(_) => formatter.write_str("cannot start the foreground service"),
            Self::StartAnswerStopped(_) => {
                formatter.write_str("the foreground service start ended without an answer")
            }
            Self::Stop(_) => formatter.write_str("cannot stop the foreground service"),
        }
    }
}

impl StdError for ServiceFailure {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::ReadLanguage(error) => Some(error),
            Self::Request(error) | Self::Stop(error) => Some(error),
            Self::Start(error) => Some(error),
            Self::StartAnswerStopped(error) => Some(error),
        }
    }
}

impl Display for HostedAppsFailure {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Open(_) => formatter.write_str("cannot open the binder of the hosted apps"),
            Self::Windows(_) => {
                formatter.write_str("cannot set up the calls to the windows of the hosted apps")
            }
            Self::Hosting(_) => formatter.write_str("hosting an app failed"),
            Self::Activities(_) => {
                formatter.write_str("cannot host other apps on the vehicle screen")
            }
            Self::ReadIdentity(_) => {
                formatter.write_str("cannot read the name and icon of a hosted app")
            }
            Self::OpenFullScreen { app, .. } => {
                write!(formatter, "cannot open the hosted app {app} full screen")
            }
        }
    }
}

impl StdError for HostedAppsFailure {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Open(error) | Self::Windows(error) | Self::ReadIdentity(error) => Some(error),
            Self::Hosting(error) => Some(error),
            Self::Activities(error) => Some(error),
            Self::OpenFullScreen { refusal, .. } => Some(refusal),
        }
    }
}

impl Display for WaitFailure {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::LocateMemory(_) => "cannot locate the file of the remembered vehicle",
            Self::ReadMemory(_) => "cannot read the remembered vehicle and waits for no vehicle",
            Self::SaveMemory(_) => "cannot save the remembered vehicle",
            Self::PathRunsExhausted => "identifiers of wireless paths are exhausted",
            Self::StartPath(_) => "cannot start a wireless path to the vehicle",
            Self::StopPath(_) => "cannot stop a wireless path to the vehicle",
            Self::CloseListenServers(_) => "cannot close the Bluetooth listen servers",
            Self::FinishPath(_) => "cannot finish a wireless path to the vehicle",
            Self::PathWorkerStopped => "a wireless path stopped without a result",
        })
    }
}

impl StdError for WaitFailure {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::LocateMemory(error) => Some(error),
            Self::ReadMemory(error) | Self::SaveMemory(error) => Some(error),
            Self::StartPath(error)
            | Self::StopPath(error)
            | Self::CloseListenServers(error)
            | Self::FinishPath(error) => Some(error),
            Self::PathRunsExhausted | Self::PathWorkerStopped => None,
        }
    }
}

impl Display for NotificationsAskFailure {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Read(_) => "cannot read whether the system allows notifications",
            Self::Request(_) => "cannot ask the system to allow notifications",
        })
    }
}

impl StdError for NotificationsAskFailure {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Read(error) => Some(error),
            Self::Request(error) => Some(error),
        }
    }
}

impl Display for SessionStartError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Material(_) => {
                formatter.write_str("cannot load the identity and device name for the session")
            }
            Self::Configuration(_) => formatter.write_str("cannot configure the AAP session"),
            Self::CodecDiscovery(_) => formatter.write_str("cannot discover the video encoders"),
            Self::Open(_) => formatter.write_str("cannot open the projection session"),
            Self::Consent(_) => formatter.write_str("cannot record the projection consent"),
            Self::Session(_) => formatter.write_str("cannot start the AAP session"),
            Self::AccessorySplit(_) => {
                formatter.write_str("cannot split the USB accessory into a reader and a writer")
            }
            Self::Stream(_) => formatter.write_str("cannot duplicate the wireless AAP stream"),
            Self::Buffer(_) => formatter.write_str("cannot size the buffer of the AAP stream"),
            Self::Spawn(_) => formatter.write_str("cannot start the AAP session worker"),
        }
    }
}

impl StdError for SessionStartError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Material(error) => Some(error),
            Self::Configuration(error) => Some(error),
            Self::CodecDiscovery(error) => Some(error),
            Self::Open(error) => Some(error),
            Self::Consent(error) => Some(error),
            Self::Session(error) => Some(error),
            Self::AccessorySplit(error) => Some(error),
            Self::Stream(error) | Self::Spawn(error) => Some(error),
            Self::Buffer(error) => Some(error),
        }
    }
}

impl Display for CompositionError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotInstalled => formatter.write_str("the composition is not installed"),
            Self::WorkerStopped => formatter.write_str("the composition worker stopped"),
            Self::SessionIdsExhausted => {
                formatter.write_str("AAP session identifiers are exhausted")
            }
            Self::PermissionQuery(_) => {
                formatter.write_str("cannot check the permissions a wireless start needs")
            }
            Self::Consent(_) => formatter.write_str("cannot accept the projection consent"),
            Self::SessionNotActive(id) => {
                write!(formatter, "AAP session {} is not active", id.as_u64())
            }
            Self::SessionStart(id) => {
                write!(formatter, "AAP session {} could not start", id.as_u64())
            }
            Self::Command(_) => formatter.write_str("cannot send the command to the AAP session"),
            Self::Service(_) => formatter.write_str("the foreground service failed"),
            Self::LocateAppAccess(_) => formatter.write_str("cannot locate the app access file"),
            Self::AppAccessUnread => {
                formatter.write_str("saved app access rules could not be read")
            }
            Self::StartAppAccessSaving(_) => {
                formatter.write_str("cannot start the thread that saves app access rules")
            }
            Self::AppAccessSave(_) => formatter.write_str("cannot save app access rules"),
            Self::LocateSecuritySettings(_) => {
                formatter.write_str("cannot locate the connection security settings file")
            }
            Self::SecuritySettingsUnread => {
                formatter.write_str("saved connection security settings could not be read")
            }
            Self::StartSecuritySettingsSaving(_) => formatter
                .write_str("cannot start the thread that saves connection security settings"),
            Self::SecuritySettingsSave(_) => {
                formatter.write_str("cannot save connection security settings")
            }
            Self::StartManagedAppsListing(_) => {
                formatter.write_str("cannot start the thread that lists launcher apps")
            }
            Self::ListManagedApps(_) => formatter.write_str("cannot list installed launcher apps"),
            Self::LocateNotificationSettings(_) => {
                formatter.write_str("cannot locate the notification settings file")
            }
            Self::NotificationSettingsUnread => {
                formatter.write_str("saved notification settings could not be read")
            }
            Self::StartNotificationSettingsSaving(_) => {
                formatter.write_str("cannot start the thread that saves notification settings")
            }
            Self::NotificationSettingsSave(_) => {
                formatter.write_str("cannot save notification settings")
            }
            Self::Notifications(_) => formatter.write_str("car notification action failed"),
            Self::LocateRememberedUsbVehicles(_) => {
                formatter.write_str("cannot locate the remembered USB vehicles file")
            }
            Self::OpenUsb(_) => formatter.write_str("cannot open the vehicle on the USB cable"),
        }
    }
}

impl StdError for CompositionError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Service(error) => Some(error),
            Self::PermissionQuery(error) => Some(error),
            Self::Command(error) => Some(error),
            Self::Consent(error) => Some(error),
            Self::LocateAppAccess(error)
            | Self::LocateSecuritySettings(error)
            | Self::LocateNotificationSettings(error)
            | Self::LocateRememberedUsbVehicles(error) => Some(error),
            Self::OpenUsb(error) => Some(error),
            Self::StartAppAccessSaving(error)
            | Self::StartSecuritySettingsSaving(error)
            | Self::StartManagedAppsListing(error)
            | Self::StartNotificationSettingsSaving(error) => Some(error),
            Self::AppAccessSave(error) => Some(error),
            Self::SecuritySettingsSave(error) => Some(error),
            Self::NotificationSettingsSave(error) => Some(error),
            Self::Notifications(error) => Some(error),
            Self::ListManagedApps(error) => Some(error),
            Self::NotInstalled
            | Self::WorkerStopped
            | Self::SessionIdsExhausted
            | Self::SessionNotActive(_)
            | Self::SessionStart(_)
            | Self::AppAccessUnread
            | Self::SecuritySettingsUnread
            | Self::NotificationSettingsUnread => None,
        }
    }
}

impl From<WorkerStopped> for CompositionError {
    fn from(_: WorkerStopped) -> Self {
        Self::WorkerStopped
    }
}

impl Display for InstallError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::AlreadyInstalled => formatter.write_str("the composition is already installed"),
            Self::Observer(_) => formatter.write_str("cannot register an observer"),
            Self::NoPageSize => formatter.write_str("the system reports no page size"),
            Self::Start(_) => formatter.write_str("cannot start the composition worker"),
            Self::StartAudio(_) => formatter.write_str("cannot start the hosted app audio"),
            Self::StartCovers(_) => {
                formatter.write_str("cannot start the thread that reads covers")
            }
        }
    }
}

impl StdError for InstallError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Observer(error) => Some(error),
            Self::Start(error) | Self::StartAudio(error) | Self::StartCovers(error) => Some(error),
            Self::AlreadyInstalled | Self::NoPageSize => None,
        }
    }
}

#[derive(Debug)]
pub enum VehicleVideoError {
    Unstartable(Unstartable),
    Start(io::Error),
    Stopped,
    StopTimedOut(Duration),
    Unsupported { codec: VideoCodec, frame: PixelSize },
    Stream(StreamError),
    StartEncoder(EncoderError),
    ReadEncoder(EncoderError),
    RequestKeyFrame(EncoderError),
    StopEncoder(EncoderError),
    Density(NumberError),
    StartScreen(io::Error),
    Host(ScreenRunError),
    ScreenStopTimedOut(Duration),
    LayoutSize(NumberError),
    Run(WindowRunError),
    Facts(ApplicationError<FactsError>),
    Configuration(ApplicationError<jni::errors::Error>),
    ReadConfiguration(lavashell_aosp::JavaObjectError),
    Palettes(ApplicationError<jni::errors::Error>),
    FollowLook(ApplicationError<jni::errors::Error>),
    Clock(ClockError),
    LocateCardsOnHome(StorageError),
    LocateHomeApps(StorageError),
    LocateSettings(StorageError),
    KeyboardLayouts(LayoutError),
    StartSettingsSaving(io::Error),
    StartHomeAppsSaving(io::Error),
    StartCardsOnHomeSaving(io::Error),
    StartWindowStreams(FenceWaiterError),
    StartTemplatedAppMaps(FenceWaiterError),
    BuildApp(AppBuildError),
    BuildTemplatedAppScreens(TemplatedAppScreensError),
    BuildScreen(VehicleScreenError),
    FrameInterval(FrameIntervalIsZero),
    Timeline(TimelineExhausted),
    Command(CommandFailure),
}

impl VehicleVideoError {
    #[must_use]
    pub fn is_encoder_reclaimed(&self) -> bool {
        matches!(
            self,
            Self::ReadEncoder(error) | Self::RequestKeyFrame(error) if error.is_reclaimed()
        )
    }
}

#[derive(Debug)]
pub enum VehicleScreenFailure {
    Part(ComponentFailure),
    Touch(VehicleTouchError),
    Clock(ClockError),
    HostedWindow(HostedWindowError<ShellWindow<HostedApp>, WindowSurfaceError, WindowCallError>),
    ActivityWindow(
        HostedWindowError<ShellWindow<HostedApp>, WindowSurfaceError, ActivityCallError>,
    ),
    ActivityWindows(ActivityWindowsError),
    WindowStream(WindowStreamError),
    WindowTouchTime(TryFromIntError),
    WindowRequest(WindowError<ShellApp>),
    WindowFrames(NumberError),
    EncoderRefused(RefusedKey),
    Configuration(ApplicationError<jni::errors::Error>),
    ReadConfiguration(lavashell_aosp::JavaObjectError),
    Palettes(ApplicationError<jni::errors::Error>),
    ThemedIcons(ApplicationError<ThemedIconsReadError>),
    SpeedEstimate(SpeedEstimateFailure),
    FollowDeviceStatus(ApplicationError<jni::errors::Error>),
    KeyboardRoom(NumberError),
    ActivityTextField(ActivityCallError),
    ParkedActivityClose(ActivityCallError),
    ProjectedTextField(WindowCallError),
    SettingsRefused(LayoutError),
    TemplatedAppMapSurface(MapSurfaceError),
    TemplatedAppMapStream(MapStreamError),
    NoVehicleDisplay,
}

impl Display for VehicleVideoError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unstartable(_) => formatter.write_str("cannot plan a run of the vehicle video"),
            Self::Start(_) => formatter.write_str("cannot start rendering the vehicle screen"),
            Self::Stopped => {
                formatter.write_str("rendering the vehicle screen stopped unexpectedly")
            }
            Self::StopTimedOut(timeout) => write!(
                formatter,
                "stopping the vehicle video thread timed out after {} ms",
                timeout.as_millis()
            ),
            Self::Unsupported { codec, frame } => write!(
                formatter,
                "the device has no {codec:?} encoder for a picture of {}x{}",
                frame.width, frame.height
            ),
            Self::Stream(_) => formatter.write_str("cannot choose the stream of the vehicle video"),
            Self::StartEncoder(_) => formatter.write_str("cannot start the vehicle video encoder"),
            Self::ReadEncoder(_) => {
                formatter.write_str("cannot read the output of the vehicle video encoder")
            }
            Self::RequestKeyFrame(_) => {
                formatter.write_str("cannot ask the vehicle video encoder for a key frame")
            }
            Self::StopEncoder(_) => formatter.write_str("cannot stop the vehicle video encoder"),
            Self::Density(_) => formatter.write_str("the vehicle reported a density out of range"),
            Self::StartScreen(_) => formatter.write_str("cannot start drawing the vehicle screen"),
            Self::Host(_) => {
                formatter.write_str("the run of the vehicle screen stopped with an error")
            }
            Self::ScreenStopTimedOut(timeout) => write!(
                formatter,
                "stopping the vehicle screen timed out after {} ms",
                timeout.as_millis()
            ),
            Self::LayoutSize(_) => formatter
                .write_str("the vehicle screen has a size that cannot fill the vehicle video"),
            Self::Run(_) => formatter.write_str("drawing the vehicle screen failed"),
            Self::Facts(_) => formatter.write_str("cannot read the facts of the vehicle screen"),
            Self::Configuration(_) => {
                formatter.write_str("cannot ask the system for its configuration")
            }
            Self::ReadConfiguration(_) => {
                formatter.write_str("cannot read the system configuration for the vehicle screen")
            }
            Self::Palettes(_) => {
                formatter.write_str("cannot read the system palettes for the vehicle screen")
            }
            Self::FollowLook(_) => formatter
                .write_str("cannot follow the dark mode and the wallpaper colours of the device"),
            Self::Clock(_) => formatter.write_str("cannot read the clock for the vehicle screen"),
            Self::LocateCardsOnHome(_) => {
                formatter.write_str("cannot locate the file containing the cards on home")
            }
            Self::LocateHomeApps(_) => formatter.write_str("Failed to locate home apps file"),
            Self::LocateSettings(_) => formatter.write_str("cannot locate the settings file"),
            Self::KeyboardLayouts(_) => {
                formatter.write_str("the shipped keyboard layouts cannot make keyboard settings")
            }
            Self::StartSettingsSaving(_) => {
                formatter.write_str("cannot start the thread that saves the settings")
            }
            Self::StartHomeAppsSaving(_) => {
                formatter.write_str("cannot start the thread that saves the home apps")
            }
            Self::StartCardsOnHomeSaving(_) => {
                formatter.write_str("cannot start the thread that saves the cards on home")
            }
            Self::StartWindowStreams(_) => {
                formatter.write_str("cannot start watching fences for hosted window streams")
            }
            Self::StartTemplatedAppMaps(_) => {
                formatter.write_str("cannot start watching fences for templated app map streams")
            }
            Self::BuildApp(_) => formatter.write_str("cannot build an app of the vehicle screen"),
            Self::BuildTemplatedAppScreens(_) => {
                formatter.write_str("cannot build the screens of the templated apps")
            }
            Self::BuildScreen(_) => formatter.write_str("cannot build the vehicle screen"),
            Self::FrameInterval(_) => {
                formatter.write_str("cannot time frames of the vehicle encoder surface")
            }
            Self::Timeline(_) => {
                formatter.write_str("cannot schedule a frame of the vehicle video")
            }
            Self::Command(_) => {
                formatter.write_str("cannot send the vehicle video to the AAP session")
            }
        }
    }
}

impl StdError for VehicleVideoError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Unstartable(error) => Some(error),
            Self::Start(error)
            | Self::StartScreen(error)
            | Self::StartSettingsSaving(error)
            | Self::StartHomeAppsSaving(error)
            | Self::StartCardsOnHomeSaving(error) => Some(error),
            Self::StartWindowStreams(error) | Self::StartTemplatedAppMaps(error) => Some(error),
            Self::Stopped
            | Self::StopTimedOut(_)
            | Self::ScreenStopTimedOut(_)
            | Self::Unsupported { .. } => None,
            Self::Stream(error) => Some(error),
            Self::StartEncoder(error)
            | Self::ReadEncoder(error)
            | Self::RequestKeyFrame(error)
            | Self::StopEncoder(error) => Some(error),
            Self::Density(error) | Self::LayoutSize(error) => Some(error),
            Self::Host(error) => Some(error),
            Self::Run(error) => Some(error),
            Self::Facts(error) => Some(error),
            Self::Configuration(error) | Self::Palettes(error) | Self::FollowLook(error) => {
                Some(error)
            }
            Self::ReadConfiguration(error) => Some(error),
            Self::Clock(error) => Some(error),
            Self::LocateCardsOnHome(error)
            | Self::LocateHomeApps(error)
            | Self::LocateSettings(error) => Some(error),
            Self::KeyboardLayouts(error) => Some(error),
            Self::BuildApp(error) => Some(error),
            Self::BuildTemplatedAppScreens(error) => Some(error),
            Self::BuildScreen(error) => Some(error),
            Self::FrameInterval(error) => Some(error),
            Self::Timeline(error) => Some(error),
            Self::Command(error) => Some(error),
        }
    }
}

impl Display for VehicleScreenFailure {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Part(_) => "cannot draw a part of the vehicle screen",
            Self::Touch(_) => "cannot pass a touch of the vehicle to the vehicle screen",
            Self::Clock(_) => "cannot read the clock for the vehicle screen",
            Self::HostedWindow(_) => "cannot show a window drawn by a hosted app",
            Self::ActivityWindow(_) => "cannot show an app on a display of its own",
            Self::ActivityWindows(_) => "cannot host apps on displays of their own",
            Self::WindowStream(_) => "cannot show the frames of a window drawn by a hosted app",
            Self::WindowTouchTime(_) => "cannot read the time of a touch on a hosted window",
            Self::WindowRequest(_) => "cannot follow a request of a hosted app on its windows",
            Self::WindowFrames(_) => "cannot place the windows of hosted apps on the vehicle screen",
            Self::EncoderRefused(_) => "the vehicle video encoder refused a key and encodes without it",
            Self::Configuration(_) => {
                "cannot ask the system for its changed configuration and keeps the earlier one"
            }
            Self::ReadConfiguration(_) => {
                "cannot read the changed system configuration and keeps the earlier one"
            }
            Self::Palettes(_) => {
                "cannot read the changed system palettes and keeps the earlier colours"
            }
            Self::ThemedIcons(_) => {
                "cannot read whether the home app themes app icons and keeps the earlier answer"
            }
            Self::SpeedEstimate(_) => "cannot estimate the speed shown on the vehicle screen",
            Self::FollowDeviceStatus(_) => {
                "cannot follow the signal and the battery of the device, which the taskbar leaves out"
            }
            Self::KeyboardRoom(_) => "cannot fit the keyboard into the vehicle screen",
            Self::ActivityTextField(_) | Self::ProjectedTextField(_) => {
                "cannot send keyboard input to the text field of an app"
            }
            Self::ParkedActivityClose(_) => "cannot close a parked hosted activity display",
            Self::SettingsRefused(_) => "the settings refused a change made on the vehicle screen",
            Self::TemplatedAppMapSurface(_) => "cannot hand a templated app the surface of its map",
            Self::TemplatedAppMapStream(_) => "cannot show the map of a templated app",
            Self::NoVehicleDisplay => {
                "the vehicle video shows less than one dp, so templated apps learn no display size"
            }
        })
    }
}

impl StdError for VehicleScreenFailure {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Part(error) => Some(error),
            Self::Touch(error) => Some(error),
            Self::Clock(error) => Some(error),
            Self::HostedWindow(error) => Some(error),
            Self::ActivityWindow(error) => Some(error),
            Self::ActivityWindows(error) => Some(error),
            Self::WindowStream(error) => Some(error),
            Self::WindowTouchTime(error) => Some(error),
            Self::WindowRequest(error) => Some(error),
            Self::WindowFrames(error) | Self::KeyboardRoom(error) => Some(error),
            Self::EncoderRefused(error) => Some(error),
            Self::Configuration(error)
            | Self::Palettes(error)
            | Self::FollowDeviceStatus(error) => Some(error),
            Self::ReadConfiguration(error) => Some(error),
            Self::ThemedIcons(error) => Some(error),
            Self::SpeedEstimate(error) => Some(error),
            Self::ActivityTextField(error) | Self::ParkedActivityClose(error) => Some(error),
            Self::ProjectedTextField(error) => Some(error),
            Self::SettingsRefused(error) => Some(error),
            Self::TemplatedAppMapSurface(error) => Some(error),
            Self::TemplatedAppMapStream(error) => Some(error),
            Self::NoVehicleDisplay => None,
        }
    }
}
