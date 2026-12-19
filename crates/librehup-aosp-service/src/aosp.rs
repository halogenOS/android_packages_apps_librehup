// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeSet;
use std::convert::Infallible;
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::mem;
use std::sync::mpsc::{Receiver, RecvError, Sender, channel};

use jni::objects::JObject;
use jni::refs::Global;
use jni::strings::JNIStr;
use jni::sys::jint;
use jni::{EnvUnowned, JValue, JavaVM, jni_sig, jni_str};
use librehup_aosp_host::{
    EntryError, Handler, JavaException, PlatformCall, boundary, call_java, enter, load_app_class,
    log_warning,
};

mod constants {
    include!(concat!(env!("OUT_DIR"), "/aosp_constants.rs"));
}

const SERVICE_CLASS: &JNIStr = jni_str!("org.halogenos.librehup.ProjectionService");
const ACCESS_NOTICE_CLASS: &JNIStr = jni_str!("org.halogenos.librehup.AccessNotice");
const POST_METHOD: &JNIStr = jni_str!("post");
const START_METHOD: &JNIStr = jni_str!("start");
const STOP_METHOD: &JNIStr = jni_str!("stop");

pub type ForegroundStart = Receiver<Result<(), ForegroundError>>;

struct Host {
    vm: JavaVM,
    context: Global<JObject<'static>>,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum ServiceType {
    ConnectedDevice,
    MediaProjection,
}

impl ServiceType {
    const fn java(self) -> jint {
        match self {
            Self::ConnectedDevice => constants::FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE,
            Self::MediaProjection => constants::FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION,
        }
    }
}

type ServiceTypes = BTreeSet<ServiceType>;

fn java_service_types(types: &ServiceTypes) -> jint {
    types.iter().fold(0, |java, service| java | service.java())
}

#[derive(Default)]
struct ServiceHandler {
    host: Option<Host>,
    shown: Option<Shown>,
    starting: Option<Starting>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ConnectionNotice {
    pub channel: String,
    pub title: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AccessNotice {
    pub channel: String,
    pub title: String,
    pub body: String,
    pub app_info: String,
}

#[derive(Clone)]
struct Shown {
    notice: ConnectionNotice,
    types: ServiceTypes,
}

struct Starting {
    shown: Shown,
    result: Sender<Result<(), ForegroundError>>,
}

struct StoreHost(Host);
struct Start {
    notice: ConnectionNotice,
    result: Sender<Result<(), ForegroundError>>,
}
struct PostAccessNotice(AccessNotice);
struct AddType {
    added: ServiceType,
    result: Sender<Result<(), ForegroundError>>,
}
struct SetTypes {
    types: ServiceTypes,
    result: Sender<Result<(), ForegroundError>>,
}
struct Started;
struct StartFailed(ForegroundError);
struct Stop;

impl PlatformCall for StoreHost {
    type Owner = ServiceHandler;
}

impl PlatformCall for Start {
    type Owner = ServiceHandler;
}

impl PlatformCall for PostAccessNotice {
    type Owner = ServiceHandler;
}

impl PlatformCall for AddType {
    type Owner = ServiceHandler;
}

impl PlatformCall for SetTypes {
    type Owner = ServiceHandler;
}

impl PlatformCall for Started {
    type Owner = ServiceHandler;
}

impl PlatformCall for StartFailed {
    type Owner = ServiceHandler;
}

impl PlatformCall for Stop {
    type Owner = ServiceHandler;
}

impl Handler<StoreHost> for ServiceHandler {
    type Output = ();
    type Error = Infallible;

    fn handle(&mut self, call: StoreHost) -> Result<Self::Output, Self::Error> {
        self.host = Some(call.0);
        Ok(())
    }
}

impl Handler<Start> for ServiceHandler {
    type Output = ();
    type Error = ForegroundError;

    fn handle(&mut self, call: Start) -> Result<Self::Output, Self::Error> {
        self.start(Starting {
            shown: Shown {
                notice: call.notice,
                types: BTreeSet::from([ServiceType::ConnectedDevice]),
            },
            result: call.result,
        })
    }
}

impl Handler<PostAccessNotice> for ServiceHandler {
    type Output = ();
    type Error = NoticeError;

    fn handle(&mut self, call: PostAccessNotice) -> Result<Self::Output, Self::Error> {
        let host = self.host.as_ref().ok_or(NoticeError::HostUnavailable)?;
        let notice = call.0;
        call_java(&host.vm, |env| {
            let class = load_app_class(env, ACCESS_NOTICE_CLASS)?;
            let channel = env.new_string(&notice.channel)?;
            let title = env.new_string(&notice.title)?;
            let body = env.new_string(&notice.body)?;
            let app_info = env.new_string(&notice.app_info)?;
            let _void = env.call_static_method(
                &class,
                POST_METHOD,
                jni_sig!(
                    "(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)V"
                ),
                &[
                    JValue::Object(&host.context),
                    JValue::Object(&channel),
                    JValue::Object(&title),
                    JValue::Object(&body),
                    JValue::Object(&app_info),
                ],
            )?;
            Ok(())
        })
        .map_err(NoticeError::Post)
    }
}

impl Handler<AddType> for ServiceHandler {
    type Output = ServiceTypes;
    type Error = ForegroundError;

    fn handle(&mut self, call: AddType) -> Result<Self::Output, Self::Error> {
        let shown = self.shown.clone().ok_or(ForegroundError::NotRunning)?;
        let types = shown.types.iter().copied().chain([call.added]).collect();
        self.start(Starting {
            shown: Shown {
                notice: shown.notice,
                types,
            },
            result: call.result,
        })?;
        Ok(shown.types)
    }
}

impl Handler<SetTypes> for ServiceHandler {
    type Output = ();
    type Error = ForegroundError;

    fn handle(&mut self, call: SetTypes) -> Result<Self::Output, Self::Error> {
        let Some(shown) = self.shown.clone() else {
            let _the_caller_stopped_waiting = call.result.send(Ok(()));
            return Ok(());
        };
        self.start(Starting {
            shown: Shown {
                notice: shown.notice,
                types: call.types,
            },
            result: call.result,
        })
    }
}

impl ServiceHandler {
    fn start(&mut self, starting: Starting) -> Result<(), ForegroundError> {
        if self.starting.is_some() {
            return Err(ForegroundError::AlreadyStarting);
        }
        let host = self.host.as_ref().ok_or(ForegroundError::HostUnavailable)?;
        let started = call_java(&host.vm, |env| {
            let service = load_app_class(env, SERVICE_CLASS)?;
            let channel = env.new_string(&starting.shown.notice.channel)?;
            let title = env.new_string(&starting.shown.notice.title)?;
            env.call_static_method(
                &service,
                START_METHOD,
                jni_sig!("(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;I)Z"),
                &[
                    JValue::Object(&host.context),
                    JValue::Object(&channel),
                    JValue::Object(&title),
                    JValue::Int(java_service_types(&starting.shown.types)),
                ],
            )?
            .z()
        })
        .map_err(ForegroundError::Start)?;
        if !started {
            return Err(ForegroundError::NotAllowedInBackground);
        }
        self.starting = Some(starting);
        Ok(())
    }

    fn stop(&mut self) -> Result<(), ForegroundError> {
        let host = self.host.as_ref().ok_or(ForegroundError::HostUnavailable)?;
        self.shown = None;
        call_java(&host.vm, |env| {
            let service = load_app_class(env, SERVICE_CLASS)?;
            let _void = env.call_static_method(
                &service,
                STOP_METHOD,
                jni_sig!("(Landroid/content/Context;)V"),
                &[JValue::Object(&host.context)],
            )?;
            Ok(())
        })
        .map_err(ForegroundError::Stop)
    }
}

impl Handler<Started> for ServiceHandler {
    type Output = ();
    type Error = Infallible;

    fn handle(&mut self, _call: Started) -> Result<Self::Output, Self::Error> {
        if let Some(starting) = self.starting.take() {
            self.shown = Some(starting.shown);
            let _the_caller_stopped_waiting = starting.result.send(Ok(()));
        }
        Ok(())
    }
}

impl Handler<StartFailed> for ServiceHandler {
    type Output = ();
    type Error = Infallible;

    fn handle(&mut self, call: StartFailed) -> Result<Self::Output, Self::Error> {
        if let Some(starting) = self.starting.take() {
            let _the_caller_stopped_waiting = starting.result.send(Err(call.0));
        }
        if self.shown.is_none()
            && let Err(error) = self.stop()
        {
            log_warning(
                "cannot stop the foreground service that failed to start",
                &error,
            );
        }
        Ok(())
    }
}

impl Handler<Stop> for ServiceHandler {
    type Output = ();
    type Error = ForegroundError;

    fn handle(&mut self, _call: Stop) -> Result<Self::Output, Self::Error> {
        self.stop()
    }
}

/// # Errors
/// Returns a typed host or actor failure, or the failure that prevented the service
/// from starting.
pub fn start(notice: ConnectionNotice) -> Result<ForegroundStart, EntryError<ForegroundError>> {
    let (result, started) = channel();
    enter(Start { notice, result })?;
    Ok(started)
}

/// # Errors
/// Returns a typed host or actor failure, or the failure of the Java call that posts the notice.
pub fn post_access_notice(notice: AccessNotice) -> Result<(), EntryError<NoticeError>> {
    enter(PostAccessNotice(notice))
}

pub struct MediaProjectionType {
    previous: ServiceTypes,
}

/// # Errors
/// Returns an error when no service runs, or the failure that kept the service from adding the
/// media projection type.
pub fn add_media_projection() -> Result<MediaProjectionType, ServiceTypeError> {
    let (result, changed) = channel();
    let previous = enter(AddType {
        added: ServiceType::MediaProjection,
        result,
    })
    .map_err(ServiceTypeError::Request)?;
    wait_for_types(&changed)?;
    Ok(MediaProjectionType { previous })
}

impl Drop for MediaProjectionType {
    fn drop(&mut self) {
        let types = mem::take(&mut self.previous);
        let (result, changed) = channel();
        let restored = enter(SetTypes { types, result })
            .map_err(ServiceTypeError::Request)
            .and_then(|()| wait_for_types(&changed));
        if let Err(error) = restored {
            log_warning("cannot remove the media projection type", &error);
        }
    }
}

fn wait_for_types(changed: &ForegroundStart) -> Result<(), ServiceTypeError> {
    changed
        .recv()
        .map_err(ServiceTypeError::Unanswered)?
        .map_err(ServiceTypeError::Change)
}

/// # Errors
/// Returns a typed host or actor failure, or the failure that prevented the service
/// from stopping.
pub fn stop() -> Result<(), EntryError<ForegroundError>> {
    enter(Stop)
}

#[derive(Debug)]
pub enum ForegroundError {
    HostUnavailable,
    AlreadyStarting,
    NotRunning,
    Start(jni::errors::Error),
    NotAllowedInBackground,
    IncompleteStart,
    StartFailed(JavaException),
    Stop(jni::errors::Error),
}

impl Display for ForegroundError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::HostUnavailable => formatter.write_str("the application context is absent"),
            Self::AlreadyStarting => {
                formatter.write_str("the foreground service is already starting")
            }
            Self::NotRunning => formatter.write_str("the foreground service is not running"),
            Self::Start(_) | Self::StartFailed(_) => {
                formatter.write_str("the foreground service could not be started")
            }
            Self::NotAllowedInBackground => formatter.write_str(
                "AOSP does not let the app start its foreground service in the background",
            ),
            Self::IncompleteStart => formatter
                .write_str("the foreground service start omitted the notification text or type"),
            Self::Stop(_) => formatter.write_str("the foreground service could not be stopped"),
        }
    }
}

impl StdError for ForegroundError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Start(error) | Self::Stop(error) => Some(error),
            Self::StartFailed(error) => Some(error),
            Self::HostUnavailable
            | Self::AlreadyStarting
            | Self::NotRunning
            | Self::NotAllowedInBackground
            | Self::IncompleteStart => None,
        }
    }
}

#[derive(Debug)]
pub enum NoticeError {
    HostUnavailable,
    Post(jni::errors::Error),
}

impl Display for NoticeError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::HostUnavailable => "the application context is absent",
            Self::Post(_) => "the notification access notice could not be posted",
        })
    }
}

impl StdError for NoticeError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::HostUnavailable => None,
            Self::Post(error) => Some(error),
        }
    }
}

#[derive(Debug)]
pub enum ServiceTypeError {
    Request(EntryError<ForegroundError>),
    Unanswered(RecvError),
    Change(ForegroundError),
}

impl Display for ServiceTypeError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("cannot change the type of the foreground service")
    }
}

impl StdError for ServiceTypeError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Request(error) => Some(error),
            Self::Unanswered(error) => Some(error),
            Self::Change(error) => Some(error),
        }
    }
}

// SAFETY: This uniquely exports NativeEntry.serviceHostCreated with the JNI
// (JNIEnv, jobject, Context) -> void signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_serviceHostCreated")]
pub extern "system" fn service_host_created(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    context: JObject<'_>,
) {
    boundary(&mut env, |env| {
        librehup_aosp_host::register_application_context(env, &context)?;
        let host = Host {
            vm: env.get_java_vm()?,
            context: env.new_global_ref(context)?,
        };
        enter(StoreHost(host))
    });
}

// SAFETY: This uniquely exports NativeEntry.serviceStarted with the JNI
// (JNIEnv, jobject) -> void signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_serviceStarted")]
pub extern "system" fn service_started(mut env: EnvUnowned<'_>, _: JObject<'_>) {
    boundary(&mut env, |_env| enter(Started));
}

// SAFETY: This uniquely exports NativeEntry.serviceStartFailed with the JNI
// (JNIEnv, jobject, Throwable) -> void signature; safe wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_serviceStartFailed")]
pub extern "system" fn service_start_failed(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    failure: JObject<'_>,
) {
    boundary(&mut env, |env| {
        let error = if failure.is_null() {
            ForegroundError::IncompleteStart
        } else {
            ForegroundError::StartFailed(JavaException::from_throwable(env, &failure)?)
        };
        enter(StartFailed(error))
    });
}
