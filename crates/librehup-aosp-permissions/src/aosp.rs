// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeSet;
use std::convert::Infallible;
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::sync::mpsc::{Receiver, RecvError, channel};

use jni::objects::{JBooleanArray, JObject, JObjectArray, JString};
use jni::refs::Global;
use jni::strings::JNIStr;
use jni::{Env, EnvUnowned, JValue, JavaVM, jni_sig, jni_str};
use librehup_aosp_host::{
    ApplicationError, EntryError, Handler, JavaException, PlatformCall, boundary, call_java, enter,
    load_app_class, with_application,
};

use crate::abilities::Abilities;
use crate::constants;
use crate::model::{
    AnswerError, Permission, PermissionResponse, PromptAnswer, Rationale, RequestId,
};
use crate::tracker::{AnswerSender, Pending, TrackError, Tracker};

mod ask_on;
mod hosted_display;
mod session_access;

pub use ask_on::{AskOnError, ask_on, ask_on_launcher, current_answers, no_longer_asked};
pub use session_access::{current_session_access, observe_session_access};

type AnswerReceiver = Receiver<Result<PermissionResponse, AnswerError>>;

const PROMPT_CLASS: &JNIStr = jni_str!("org.halogenos.librehup.PermissionPrompt");
const REQUEST_METHOD: &JNIStr = jni_str!("request");

struct Host {
    vm: JavaVM,
    activity: Global<JObject<'static>>,
}

impl Host {
    fn is(&self, activity: &Global<JObject<'static>>) -> jni::errors::Result<bool> {
        call_java(&self.vm, |env| env.is_same_object(&self.activity, activity))
    }
}

#[derive(Default)]
struct PermissionHandler {
    launcher: Option<Host>,
    tracker: Tracker<Host>,
}

struct StoreHost(Host);
struct ClearHost(Global<JObject<'static>>);

enum PromptOn {
    Launcher,
    Activity(Host),
}

struct RequestPermissions {
    on: PromptOn,
    permissions: BTreeSet<Permission>,
    no_longer_asked: BTreeSet<Permission>,
    answers: Option<AnswerSender>,
}

struct RawResponse {
    request_id: RequestId,
    names: Vec<String>,
    grants: Vec<bool>,
    rationales: Vec<Rationale>,
}

struct PromptFailed {
    request_id: RequestId,
    failure: JavaException,
}

impl PlatformCall for StoreHost {
    type Owner = PermissionHandler;
}

impl PlatformCall for ClearHost {
    type Owner = PermissionHandler;
}

impl PlatformCall for RequestPermissions {
    type Owner = PermissionHandler;
}

impl PlatformCall for RawResponse {
    type Owner = PermissionHandler;
}

impl PlatformCall for PromptFailed {
    type Owner = PermissionHandler;
}

impl Handler<StoreHost> for PermissionHandler {
    type Output = ();
    type Error = Infallible;

    fn handle(&mut self, call: StoreHost) -> Result<Self::Output, Self::Error> {
        self.launcher = Some(call.0);
        Ok(())
    }
}

impl Handler<ClearHost> for PermissionHandler {
    type Output = ();
    type Error = HostError;

    fn handle(&mut self, call: ClearHost) -> Result<Self::Output, Self::Error> {
        if let Some(launcher) = &self.launcher
            && launcher.is(&call.0).map_err(HostError::Clear)?
        {
            self.launcher = None;
        }
        self.tracker
            .fail_shown_on(&AnswerError::HostLost, |host| host.is(&call.0))
            .map_err(HostError::Clear)
    }
}

impl Handler<RequestPermissions> for PermissionHandler {
    type Output = ();
    type Error = RequestError;

    fn handle(&mut self, call: RequestPermissions) -> Result<Self::Output, Self::Error> {
        let host = match call.on {
            PromptOn::Launcher => {
                let launcher = self
                    .launcher
                    .as_ref()
                    .ok_or(RequestError::HostUnavailable)?;
                Host {
                    vm: launcher.vm.clone(),
                    activity: call_java(&launcher.vm, |env| {
                        env.new_global_ref(&launcher.activity)
                    })?,
                }
            }
            PromptOn::Activity(host) => host,
        };
        let rationale_before = ask_on::rationales_shown(&host, &call.permissions)?;
        let (id, pending) = self.tracker.insert(Pending {
            host,
            expected: call.permissions,
            rationale_before,
            no_longer_asked: call.no_longer_asked,
            answers: call.answers,
        })?;
        let result = request(&pending.host, id, &pending.expected);
        if result.is_err() {
            self.tracker.forget(id);
        }
        result
    }
}

impl Handler<RawResponse> for PermissionHandler {
    type Output = ();
    type Error = Infallible;

    fn handle(&mut self, call: RawResponse) -> Result<Self::Output, Self::Error> {
        let Some(pending) = self.tracker.remove(call.request_id) else {
            return Ok(());
        };
        let response = decode_response(call, &pending);
        pending.answer(response);
        Ok(())
    }
}

impl Handler<PromptFailed> for PermissionHandler {
    type Output = ();
    type Error = Infallible;

    fn handle(&mut self, call: PromptFailed) -> Result<Self::Output, Self::Error> {
        if let Some(pending) = self.tracker.remove(call.request_id) {
            pending.answer(Err(AnswerError::Prompt(call.failure)));
        }
        Ok(())
    }
}

fn decode_response(
    response: RawResponse,
    pending: &Pending<Host>,
) -> Result<PermissionResponse, AnswerError> {
    if response.names.is_empty() {
        return Err(AnswerError::Interrupted);
    }
    if response.names.len() != response.grants.len() {
        return Err(AnswerError::AnswerCountMismatch {
            permissions: response.names.len(),
            grants: response.grants.len(),
        });
    }
    let answers = response
        .names
        .into_iter()
        .zip(response.grants)
        .zip(response.rationales)
        .map(|((name, granted), rationale_after)| {
            let permission = Permission::from_manifest_name(&name)
                .ok_or(AnswerError::UnknownPermission(name))?;
            let answer = if granted {
                PromptAnswer::Allowed
            } else {
                PromptAnswer::Refused { rationale_after }
            };
            Ok((permission, pending.grant(permission, answer)))
        })
        .collect::<Result<Vec<_>, AnswerError>>()?;
    PermissionResponse::new(response.request_id, pending.expected.clone(), answers)
}

fn request(
    host: &Host,
    id: RequestId,
    permissions: &BTreeSet<Permission>,
) -> Result<(), RequestError> {
    if permissions.is_empty() {
        return Err(RequestError::EmptyRequest);
    }
    call_java(&host.vm, |env| {
        let names = permissions
            .iter()
            .map(|permission| env.new_string(permission.manifest_name()))
            .collect::<Result<Vec<_>, _>>()?;
        let first = names.first().ok_or(jni::errors::Error::IndexOutOfBounds)?;
        let array = JObjectArray::<JString>::new(env, names.len(), first)?;
        for (index, name) in names.iter().enumerate().skip(1) {
            array.set_element(env, index, name)?;
        }
        let prompt = load_app_class(env, PROMPT_CLASS)?;
        let _void = env.call_static_method(
            &prompt,
            REQUEST_METHOD,
            jni_sig!("(Landroid/app/Activity;[Ljava/lang/String;I)V"),
            &[
                JValue::Object(&host.activity),
                JValue::Object(&array),
                JValue::Int(i32::from(id.as_u16())),
            ],
        )?;
        Ok(())
    })
    .map_err(RequestError::Prompt)
}

/// # Errors
/// Returns an unavailable-host or JNI query failure.
pub fn current_grants(
    permissions: &BTreeSet<Permission>,
) -> Result<BTreeSet<Permission>, RequestError> {
    with_application(|env, context| {
        permissions
            .iter()
            .filter_map(|permission| {
                holds_permission(env, context, permission.manifest_name())
                    .map(|held| held.then_some(*permission))
                    .transpose()
            })
            .collect()
    })
    .map_err(RequestError::CurrentGrants)
}

/// # Errors
/// Returns an unavailable-host or JNI query failure.
pub fn missing_grants(
    permissions: &BTreeSet<Permission>,
) -> Result<BTreeSet<Permission>, RequestError> {
    let granted = current_grants(permissions)?;
    Ok(permissions.difference(&granted).copied().collect())
}

/// # Errors
/// Returns an unavailable application or a JNI query failure.
pub fn current_abilities() -> Result<Abilities, ApplicationError<jni::errors::Error>> {
    with_application(|env, context| {
        Ok(Abilities {
            audio_routing: holds_permission(env, context, constants::MODIFY_AUDIO_ROUTING)?,
            hosted_display: hosted_display::holds_hosted_display_rights(env, context)?,
        })
    })
}

pub(crate) fn holds_permission(
    env: &mut Env<'_>,
    context: &JObject<'static>,
    manifest_name: &str,
) -> jni::errors::Result<bool> {
    let name = env.new_string(manifest_name)?;
    let result = env.call_method(
        context,
        jni_str!("checkSelfPermission"),
        jni_sig!("(Ljava/lang/String;)I"),
        &[JValue::Object(&name)],
    )?;
    Ok(result.i()? == constants::PERMISSION_GRANTED)
}

/// # Errors
/// Rejects an empty request, exhausted identifiers and prompt failures.
pub fn show_permission_prompt(
    permissions: BTreeSet<Permission>,
) -> Result<(), EntryError<RequestError>> {
    enter(RequestPermissions {
        on: PromptOn::Launcher,
        permissions,
        no_longer_asked: BTreeSet::new(),
        answers: None,
    })
}

fn enter_request(
    on: PromptOn,
    permissions: BTreeSet<Permission>,
    no_longer_asked: BTreeSet<Permission>,
) -> Result<AnswerReceiver, EntryError<RequestError>> {
    let (answers, receive) = channel();
    enter(RequestPermissions {
        on,
        permissions,
        no_longer_asked,
        answers: Some(answers),
    })?;
    Ok(receive)
}

fn answer_of(
    request: Result<AnswerReceiver, EntryError<RequestError>>,
) -> Result<PermissionResponse, AskError> {
    request
        .map_err(AskError::Request)?
        .recv()
        .map_err(AskError::AnswerStopped)?
        .map_err(AskError::Answer)
}

#[derive(Debug)]
pub enum AskError {
    Request(EntryError<RequestError>),
    Answer(AnswerError),
    AnswerStopped(RecvError),
}

impl Display for AskError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Request(_) => "cannot request the permissions",
            Self::Answer(_) => "cannot read the permission answer",
            Self::AnswerStopped(_) => "the permission request ended without an answer",
        })
    }
}

impl StdError for AskError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Request(error) => Some(error),
            Self::Answer(error) => Some(error),
            Self::AnswerStopped(error) => Some(error),
        }
    }
}

#[derive(Debug)]
pub enum RequestError {
    EmptyRequest,
    RequestIdsExhausted,
    HostUnavailable,
    Prompt(jni::errors::Error),
    CurrentGrants(ApplicationError<jni::errors::Error>),
}

impl From<TrackError> for RequestError {
    fn from(error: TrackError) -> Self {
        match error {
            TrackError::EmptyRequest => Self::EmptyRequest,
            TrackError::RequestIdsExhausted => Self::RequestIdsExhausted,
        }
    }
}

impl From<jni::errors::Error> for RequestError {
    fn from(error: jni::errors::Error) -> Self {
        Self::Prompt(error)
    }
}

impl Display for RequestError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EmptyRequest => formatter.write_str("a permission request cannot be empty"),
            Self::RequestIdsExhausted => {
                formatter.write_str("permission request identifiers are exhausted")
            }
            Self::HostUnavailable => formatter.write_str("the permission prompt needs an activity"),
            Self::Prompt(_) => formatter.write_str("the permission prompt failed"),
            Self::CurrentGrants(_) => formatter.write_str("cannot read the permissions granted"),
        }
    }
}

impl StdError for RequestError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Prompt(error) => Some(error),
            Self::CurrentGrants(error) => Some(error),
            Self::EmptyRequest | Self::RequestIdsExhausted | Self::HostUnavailable => None,
        }
    }
}

#[derive(Debug)]
enum HostError {
    Clear(jni::errors::Error),
}

impl Display for HostError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Clear(_) => formatter.write_str("cannot compare activity references"),
        }
    }
}

impl StdError for HostError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Clear(error) => Some(error),
        }
    }
}

// SAFETY: This uniquely exports NativeEntry.permissionHostCreated with the JNI
// (JNIEnv, jobject, Activity) -> void signature; safe wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_permissionHostCreated")]
pub extern "system" fn permission_host_created(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    activity: JObject<'_>,
) {
    boundary(&mut env, |env| {
        let host = Host {
            vm: env.get_java_vm()?,
            activity: env.new_global_ref(activity)?,
        };
        enter(StoreHost(host))
    });
}

// SAFETY: The JVM binds `external fun permissionActivityDestroyed(activity: Activity)` of
// NativeEntry.kt only to an exported symbol with this JNI name, so the entry has no safe form. Its
// (JNIEnv, jobject, Activity) -> void parameters were compared with that declaration by hand, and
// the safe jni wrappers keep that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_permissionActivityDestroyed")]
pub extern "system" fn permission_activity_destroyed(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    activity: JObject<'_>,
) {
    boundary(&mut env, |env| {
        let activity = env.new_global_ref(activity)?;
        enter(ClearHost(activity))
    });
}

// SAFETY: The JVM binds `external fun permissionsAnswered(activity: Activity, requestCode: Int,
// permissions: Array<out String>, grants: BooleanArray)` of NativeEntry.kt only to an exported
// symbol with this JNI name, so the entry has no safe form. Its (JNIEnv, jobject, Activity, int,
// String[], boolean[]) -> void parameters were compared with that declaration by hand, and the safe
// jni wrappers keep that ABI and the array types.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_permissionsAnswered")]
pub extern "system" fn permissions_answered(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    activity: JObject<'_>,
    request_code: i32,
    permissions: JObjectArray<'_, JString<'_>>,
    grants: JBooleanArray<'_>,
) {
    boundary(&mut env, |env| {
        let Some(request_id) = RequestId::from_request_code(request_code) else {
            return Ok(());
        };
        let mut names = Vec::new();
        let mut rationales = Vec::new();
        for index in 0..permissions.len(env)? {
            let name = permissions.get_element(env, index)?;
            rationales.push(ask_on::rationale(env, &activity, &name)?);
            names.push(name.mutf8_chars(env)?.to_str().into_owned());
        }
        let mut raw_grants = vec![false; grants.len(env)?];
        grants.get_region(env, 0, &mut raw_grants)?;
        enter(RawResponse {
            request_id,
            names,
            grants: raw_grants,
            rationales,
        })
    });
}

// SAFETY: This uniquely exports NativeEntry.permissionPromptFailed with the JNI
// (JNIEnv, jobject, int, Throwable) -> void signature; safe wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_permissionPromptFailed")]
pub extern "system" fn permission_prompt_failed(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    request_code: i32,
    failure: JObject<'_>,
) {
    boundary(&mut env, |env| {
        let Some(request_id) = RequestId::from_request_code(request_code) else {
            return Ok(());
        };
        enter(PromptFailed {
            request_id,
            failure: JavaException::from_throwable(env, &failure)?,
        })
    });
}
