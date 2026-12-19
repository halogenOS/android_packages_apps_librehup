// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::convert::Infallible;

use jni::objects::{IntoAuto, JObject};
use jni::strings::JNIStr;
use jni::{Env, EnvUnowned, JValue, jni_sig, jni_str};
use librehup_aosp_host::{
    AlreadyRegistered, ApplicationError, EntryError, NotRegistered, Observer, boundary,
    catch_java_exception, load_app_class, with_application,
};

use crate::aosp::holds_permission;
use crate::constants;
use crate::{SessionAccess, SessionAccessChanged};

const LISTENER_CLASS: &JNIStr = jni_str!("org.halogenos.librehup.SessionAccessListener");

static ACCESS_CHANGED: Observer<SessionAccessChanged> =
    Observer::new("the access to the media sessions");

/// # Errors
/// Returns an error when an observer is already registered.
pub fn observe_session_access(
    observer: impl Fn(SessionAccessChanged) + Send + Sync + 'static,
) -> Result<(), AlreadyRegistered> {
    ACCESS_CHANGED.register(observer)
}

/// # Errors
/// Returns an unavailable application or a JNI query failure.
pub fn current_session_access() -> Result<SessionAccess, ApplicationError<jni::errors::Error>> {
    with_application(|env, context| {
        if holds_permission(env, context, constants::MEDIA_CONTENT_CONTROL)? {
            Ok(SessionAccess::MediaContentControl)
        } else if listener_access_granted(env, context)? {
            Ok(SessionAccess::NotificationListener)
        } else {
            Ok(SessionAccess::Unavailable)
        }
    })
}

fn listener_access_granted(
    env: &mut Env<'_>,
    context: &JObject<'static>,
) -> jni::errors::Result<bool> {
    let listener = load_app_class(env, LISTENER_CLASS)?.auto();
    let component = env
        .new_object(
            jni_str!("android/content/ComponentName"),
            jni_sig!("(Landroid/content/Context;Ljava/lang/Class;)V"),
            &[JValue::Object(context), JValue::Object(&listener)],
        )
        .map_err(|error| catch_java_exception(env, error))?
        .auto();
    let manager_class = env
        .find_class(jni_str!("android/app/NotificationManager"))
        .map_err(|error| catch_java_exception(env, error))?
        .auto();
    let manager = env
        .call_method(
            context,
            jni_str!("getSystemService"),
            jni_sig!("(Ljava/lang/Class;)Ljava/lang/Object;"),
            &[JValue::Object(&manager_class)],
        )
        .and_then(jni::JValueOwned::l)
        .map_err(|error| catch_java_exception(env, error))?
        .auto();
    env.call_method(
        &manager,
        jni_str!("isNotificationListenerAccessGranted"),
        jni_sig!("(Landroid/content/ComponentName;)Z"),
        &[JValue::Object(&component)],
    )
    .and_then(jni::JValueOwned::z)
    .map_err(|error| catch_java_exception(env, error))
}

// SAFETY: The JVM binds `external fun sessionAccessChanged()` of NativeEntry.kt only to an
// exported symbol with this JNI name, so the entry has no safe form. Its (JNIEnv, jobject) -> void
// parameters were compared with that declaration by hand, and the safe JNI wrappers keep that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_sessionAccessChanged")]
pub extern "system" fn session_access_changed(mut env: EnvUnowned<'_>, _: JObject<'_>) {
    boundary(&mut env, |_env| {
        match ACCESS_CHANGED.notify(SessionAccessChanged) {
            Ok(()) | Err(NotRegistered { .. }) => Ok::<(), EntryError<Infallible>>(()),
        }
    });
}
