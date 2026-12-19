// SPDX-License-Identifier: GPL-3.0-only
use std::convert::Infallible;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread::JoinHandle;

use jni::objects::JObject;
use jni::strings::JNIStr;
use jni::sys::jboolean;
use jni::{EnvUnowned, JValue, jni_sig, jni_str};
use librehup_aosp_host::{
    EntryError, Reply, boundary, load_app_class, log_warning, with_application,
};
use librehup_notifications::{
    NotificationAccessStatus, NotificationKey, NotificationSettings, NotificationTapOutcome,
    VehicleNotification,
};
use librehup_projection_api::{ProjectionMode, SessionId};
use librehup_settings_core::{
    AppAccess, AppAccessKey, AppAccessPolicy, ConnectionSecuritySettings, ManagedApp,
};
use librehup_usb_transport::UsbVehicleIdentity;
use librehup_wireless_transport::PairedVehicle;

use crate::audio_thread::AudioThread;
use crate::cover_thread::CoverThread;
use crate::inbox::Inbox;
use crate::now_playing_relay::NowPlayingRelay;
use crate::vehicle_certificate::VehicleCertificateStatus;
use crate::worker::{
    AppAccessMessage, NotificationsMessage, ProjectionModeMessage, SecurityMessage,
    TemplatedAppMessage, UsbGuardMessage, VehicleCertificateMessage, VehicleCertificateRequest,
    Worker, WorkerMessage,
};
use crate::{CompositionError, Event, InstallError};

struct WorkerHandle {
    messages: Inbox<WorkerMessage>,
    _thread: JoinHandle<()>,
}

const DEVICE_LOCK_MONITOR: &JNIStr = jni_str!("org.halogenos.librehup.DeviceLockMonitor");

static WORKER: OnceLock<WorkerHandle> = OnceLock::new();
static INITIAL_DEVICE_LOCKED: AtomicBool = AtomicBool::new(true);

/// # Errors
/// Returns observer-registration or worker-startup failures.
pub fn install(events: impl FnMut(Event) + Send + 'static) -> Result<(), InstallError> {
    if WORKER.get().is_some() {
        return Err(InstallError::AlreadyInstalled);
    }
    let (messages, receiver) = Inbox::new();
    register_platform_observers(&messages)?;
    register_usb_observers(&messages)?;
    let audio = AudioThread::start(messages.clone())?;
    let now_playing = NowPlayingRelay::new(CoverThread::start(messages.clone())?);
    let worker = Worker::new(
        messages.clone(),
        Box::new(events),
        audio,
        now_playing,
        INITIAL_DEVICE_LOCKED.load(Ordering::Acquire),
    );
    let thread = std::thread::Builder::new()
        .spawn(move || worker.run(&receiver))
        .map_err(InstallError::Start)?;
    WORKER
        .set(WorkerHandle {
            messages,
            _thread: thread,
        })
        .map_err(|_| InstallError::AlreadyInstalled)
}

fn register_platform_observers(messages: &Inbox<WorkerMessage>) -> Result<(), InstallError> {
    let lifecycle_messages = messages.clone();
    librehup_aosp_host::launcher::observe(move |lifecycle| {
        lifecycle_messages.post(WorkerMessage::Lifecycle(lifecycle));
    })
    .map_err(InstallError::Observer)?;
    let hosted_app_messages = messages.clone();
    librehup_aosp_hosted_apps::observe(Arc::default(), move |change| {
        hosted_app_messages.post(WorkerMessage::HostedApp(change));
    })
    .map_err(InstallError::Observer)?;
    let templated_app_messages = messages.clone();
    librehup_aosp_templated_app_host::observe(move |change| {
        templated_app_messages.post(WorkerMessage::TemplatedApps(TemplatedAppMessage::Changed(
            change,
        )));
    })
    .map_err(InstallError::Observer)?;
    let device_media_messages = messages.clone();
    librehup_aosp_media_sessions::observe(move |change| {
        device_media_messages.post(WorkerMessage::DeviceMedia(change));
    })
    .map_err(InstallError::Observer)?;
    let notification_messages = messages.clone();
    librehup_aosp_notifications::observe(move |change| {
        notification_messages.post(WorkerMessage::DeviceNotifications(change));
    })
    .map_err(InstallError::Observer)?;
    let consent_messages = messages.clone();
    librehup_aosp_playback_capture::observe_consent(move |screen| {
        consent_messages.post(WorkerMessage::CaptureConsentOpened(screen));
    })
    .map_err(InstallError::Observer)?;
    let playback_messages = messages.clone();
    librehup_aosppriv_audio_policy::observe(move |report| {
        playback_messages.post(WorkerMessage::OtherAppsPlaybackReported(report));
    })
    .map_err(InstallError::Observer)?;
    let emptied_messages = messages.clone();
    librehup_aosppriv_hosted_activities::observe(move |emptied| {
        emptied_messages.post(WorkerMessage::DisplayEmptied(emptied));
    })
    .map_err(InstallError::Observer)?;
    let foregrounded_messages = messages.clone();
    librehup_aosppriv_hosted_activities::observe_foregrounded(move |foregrounded| {
        foregrounded_messages.post(WorkerMessage::DisplayActivityForegrounded(foregrounded));
    })
    .map_err(InstallError::Observer)?;
    let field_messages = messages.clone();
    librehup_aosppriv_hosted_activities::observe_fields(move |report| {
        field_messages.post(WorkerMessage::FieldShown(report));
    })
    .map_err(InstallError::Observer)?;
    let look_messages = messages.clone();
    librehup_aosp_screen::observe_system_look(move |change| {
        look_messages.post(WorkerMessage::SystemLook(change));
    })
    .map_err(InstallError::Observer)?;
    let device_messages = messages.clone();
    librehup_aosp_device_status::observe(move |change| {
        device_messages.post(WorkerMessage::DeviceStatus(change));
    })
    .map_err(InstallError::Observer)?;
    let signal_messages = messages.clone();
    librehup_aosp_wireless::observe_vehicle_signals(move |signal| {
        signal_messages.post(WorkerMessage::VehicleSignal(signal));
    })
    .map_err(InstallError::Observer)?;
    let access_messages = messages.clone();
    librehup_aosp_permissions::observe_session_access(move |changed| {
        access_messages.post(WorkerMessage::SessionAccessChanged(changed));
    })
    .map_err(InstallError::Observer)
}

fn register_usb_observers(messages: &Inbox<WorkerMessage>) -> Result<(), InstallError> {
    let cable_messages = messages.clone();
    librehup_usb_transport::observe_cable(move |cable| {
        cable_messages.post(WorkerMessage::UsbCable(cable));
    })
    .map_err(InstallError::Observer)?;
    let usb_present_messages = messages.clone();
    librehup_usb_transport::observe_usb_present(move |identity| {
        usb_present_messages.post(WorkerMessage::UsbGuard(UsbGuardMessage::Present(identity)));
    })
    .map_err(InstallError::Observer)?;
    let usb_attach_messages = messages.clone();
    librehup_usb_transport::observe_usb_attach(move |attach| {
        usb_attach_messages.post(WorkerMessage::UsbGuard(UsbGuardMessage::Attached(attach)));
    })
    .map_err(InstallError::Observer)?;
    let usb_approved_messages = messages.clone();
    librehup_usb_transport::observe_usb_approved_by_user(move |identity| {
        usb_approved_messages.post(WorkerMessage::UsbGuard(UsbGuardMessage::ApprovedByUser(
            identity,
        )));
    })
    .map_err(InstallError::Observer)
}

/// # Errors
/// Returns worker failures.
pub fn connect_wireless(vehicle: PairedVehicle) -> Result<(), CompositionError> {
    ask(|reply| WorkerMessage::ConnectWireless { vehicle, reply })
}

/// # Errors
/// Returns stale-consent, session-start or worker failures.
pub fn consent(id: SessionId) -> Result<(), CompositionError> {
    ask(|reply| WorkerMessage::Consent { id, reply })
}

/// # Errors
/// Returns cancellation, shutdown, service or worker failures.
pub fn stop() -> Result<(), CompositionError> {
    ask(WorkerMessage::Stop)
}

/// # Errors
/// Returns worker failures.
pub fn set_projection_mode(mode: ProjectionMode) -> Result<(), CompositionError> {
    ask(|reply| WorkerMessage::ProjectionMode(ProjectionModeMessage::Set { mode, reply }))
}

/// # Errors
/// Returns worker failures.
pub fn arm_safe_mode() -> Result<(), CompositionError> {
    ask(|reply| WorkerMessage::ProjectionMode(ProjectionModeMessage::ArmSafe(reply)))
}

/// # Errors
/// Returns worker failures.
pub fn disarm_safe_mode() -> Result<(), CompositionError> {
    ask(|reply| WorkerMessage::ProjectionMode(ProjectionModeMessage::DisarmSafe(reply)))
}

/// # Errors
/// Returns worker failures.
pub fn vehicle_certificate_status() -> Result<VehicleCertificateStatus, CompositionError> {
    ask(|reply| WorkerMessage::VehicleCertificate(VehicleCertificateMessage::Read(reply)))
}

/// # Errors
/// Returns storage or worker failures.
pub fn app_access_policy() -> Result<AppAccessPolicy, CompositionError> {
    ask(|reply| WorkerMessage::AppAccess(AppAccessMessage::Read(reply)))
}

/// # Errors
/// Returns storage or worker failures.
pub fn set_app_access(
    key: AppAccessKey,
    access: AppAccess,
) -> Result<AppAccessPolicy, CompositionError> {
    ask(|reply| WorkerMessage::AppAccess(AppAccessMessage::Set { key, access, reply }))
}

/// # Errors
/// Returns storage or worker failures.
pub fn set_app_access_lock_all(lock_all: bool) -> Result<AppAccessPolicy, CompositionError> {
    ask(|reply| WorkerMessage::AppAccess(AppAccessMessage::SetLockAll { lock_all, reply }))
}

/// # Errors
/// Returns storage or worker failures.
pub fn read_security_settings() -> Result<ConnectionSecuritySettings, CompositionError> {
    ask(|reply| WorkerMessage::Security(SecurityMessage::Read(reply)))
}

/// # Errors
/// Returns storage or worker failures.
pub fn set_security_settings(
    settings: ConnectionSecuritySettings,
) -> Result<ConnectionSecuritySettings, CompositionError> {
    ask(|reply| WorkerMessage::Security(SecurityMessage::Set { settings, reply }))
}

pub(crate) fn report_device_lock_state(locked: bool) {
    INITIAL_DEVICE_LOCKED.store(locked, Ordering::Release);
    if let Some(worker) = WORKER.get() {
        worker
            .messages
            .post(WorkerMessage::DeviceLockChanged(locked));
    }
}

pub(crate) fn query_device_locked() -> bool {
    let queried = with_application(|env, context| {
        let class = load_app_class(env, DEVICE_LOCK_MONITOR)?;
        env.call_static_method(
            &class,
            jni_str!("isDeviceLocked"),
            jni_sig!("(Landroid/content/Context;)Z"),
            &[JValue::Object(context)],
        )?
        .z()
    });
    match queried {
        Ok(locked) => {
            INITIAL_DEVICE_LOCKED.store(locked, Ordering::Release);
            locked
        }
        Err(error) => {
            log_warning("cannot read whether the device is locked", &error);
            true
        }
    }
}

/// # Errors
/// Returns worker or USB open failures.
pub fn confirm_usb_vehicle(identity: UsbVehicleIdentity) -> Result<(), CompositionError> {
    ask(|reply| WorkerMessage::UsbGuard(UsbGuardMessage::Confirm { identity, reply }))
}

pub fn dismiss_usb_vehicle() {
    if let Some(worker) = WORKER.get() {
        worker
            .messages
            .post(WorkerMessage::UsbGuard(UsbGuardMessage::Dismiss));
    }
}

/// # Errors
/// Returns worker or USB open failures.
pub fn open_usb_vehicle() -> Result<(), CompositionError> {
    ask(|reply| WorkerMessage::UsbGuard(UsbGuardMessage::OpenCurrent(reply)))
}

/// # Errors
/// Returns package query or worker failures.
pub fn list_managed_apps() -> Result<Vec<ManagedApp>, CompositionError> {
    ask(|reply| WorkerMessage::AppAccess(AppAccessMessage::ListManagedApps(reply)))
}

/// # Errors
/// Returns storage or worker failures.
pub fn notification_settings() -> Result<NotificationSettings, CompositionError> {
    ask(|reply| WorkerMessage::Notifications(NotificationsMessage::ReadSettings(reply)))
}

/// # Errors
/// Returns storage or worker failures.
pub fn set_notification_settings(
    settings: NotificationSettings,
) -> Result<NotificationSettings, CompositionError> {
    ask(|reply| WorkerMessage::Notifications(NotificationsMessage::SetSettings { settings, reply }))
}

/// # Errors
/// Returns listener access query or worker failures.
pub fn notification_access_status() -> Result<NotificationAccessStatus, CompositionError> {
    ask(|reply| WorkerMessage::Notifications(NotificationsMessage::ReadAccess(reply)))
}

/// # Errors
/// Returns activity launch or worker failures.
pub fn open_notification_access_settings() -> Result<(), CompositionError> {
    ask(|reply| WorkerMessage::Notifications(NotificationsMessage::OpenAccessSettings(reply)))
}

/// # Errors
/// Returns worker failures.
pub fn active_notifications() -> Result<Vec<VehicleNotification>, CompositionError> {
    ask(|reply| WorkerMessage::Notifications(NotificationsMessage::ReadActive(reply)))
}

/// # Errors
/// Returns session or notification bridge failures.
pub fn dismiss_notification(id: SessionId, key: NotificationKey) -> Result<(), CompositionError> {
    ask(|reply| WorkerMessage::Notifications(NotificationsMessage::Dismiss { id, key, reply }))
}

/// # Errors
/// Returns session or notification bridge failures.
pub fn dismiss_all_notifications(id: SessionId) -> Result<(), CompositionError> {
    ask(|reply| WorkerMessage::Notifications(NotificationsMessage::DismissAll { id, reply }))
}

/// # Errors
/// Returns session or worker failures.
pub fn tap_notification(
    id: SessionId,
    key: NotificationKey,
) -> Result<NotificationTapOutcome, CompositionError> {
    ask(|reply| WorkerMessage::Notifications(NotificationsMessage::Tap { id, key, reply }))
}

/// # Errors
/// Returns worker failures.
pub fn allow_vehicle_certificate_download() -> Result<(), CompositionError> {
    change_vehicle_certificate(VehicleCertificateRequest::Allow)
}

/// # Errors
/// Returns worker failures.
pub fn revoke_vehicle_certificate_consent() -> Result<(), CompositionError> {
    change_vehicle_certificate(VehicleCertificateRequest::RevokeConsent)
}

/// # Errors
/// Returns worker failures.
pub fn remove_vehicle_certificate() -> Result<(), CompositionError> {
    change_vehicle_certificate(VehicleCertificateRequest::Remove)
}

/// # Errors
/// Returns worker failures.
pub fn check_vehicle_certificate_update() -> Result<(), CompositionError> {
    change_vehicle_certificate(VehicleCertificateRequest::CheckForUpdate)
}

pub fn set_device_screen_visible(visible: bool) {
    if let Some(worker) = WORKER.get() {
        worker
            .messages
            .post(WorkerMessage::DeviceScreenVisible(visible));
    }
}

fn change_vehicle_certificate(request: VehicleCertificateRequest) -> Result<(), CompositionError> {
    ask(|reply| {
        WorkerMessage::VehicleCertificate(VehicleCertificateMessage::Change { request, reply })
    })
}

fn ask<T>(
    request: impl FnOnce(Reply<Result<T, CompositionError>>) -> WorkerMessage,
) -> Result<T, CompositionError> {
    WORKER
        .get()
        .ok_or(CompositionError::NotInstalled)?
        .messages
        .ask(request)?
}

// SAFETY: The JVM binds `external fun deviceLockStateChanged(locked: Boolean)` of NativeEntry.kt
// only to an exported symbol with this JNI name, so the entry has no safe form. Its (JNIEnv,
// jobject, jboolean) -> void parameters match that declaration, and the safe JNI wrappers preserve
// that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_deviceLockStateChanged")]
pub extern "system" fn device_lock_state_changed(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    locked: jboolean,
) {
    boundary(&mut env, |_env| {
        report_device_lock_state(locked);
        Ok::<(), EntryError<Infallible>>(())
    });
}
