// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use jni::EnvUnowned;
use jni::objects::{JObject, JString};
use jni::sys::{jint, jlong};
use librehup_aosp_host::{AlreadyRegistered, EntryError, Observer, boundary};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DisplayEmptied {
    pub(crate) registration: jlong,
    pub(crate) display: jint,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DisplayActivityForegrounded {
    pub(crate) registration: jlong,
    pub(crate) display: jint,
    pub(crate) top_package: String,
}

static EMPTIED: Observer<DisplayEmptied> =
    Observer::new("the hosted activity displays whose last activity finished");

static FOREGROUNDED: Observer<DisplayActivityForegrounded> =
    Observer::new("the hosted activity displays where an activity returned to the front");

/// # Errors
/// Returns an error when an observer is already registered.
pub fn observe(
    post: impl Fn(DisplayEmptied) + Send + Sync + 'static,
) -> Result<(), AlreadyRegistered> {
    EMPTIED.register(post)
}

/// # Errors
/// Returns an error when an observer is already registered.
pub fn observe_foregrounded(
    post: impl Fn(DisplayActivityForegrounded) + Send + Sync + 'static,
) -> Result<(), AlreadyRegistered> {
    FOREGROUNDED.register(post)
}

// SAFETY: This uniquely exports HostedActivitiesNative.displayEmptied with the JNI
// (JNIEnv, jobject, long, int) -> void signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_HostedActivitiesNative_displayEmptied")]
pub extern "system" fn display_emptied(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    registration: jlong,
    display: jint,
) {
    boundary(&mut env, |_env| {
        EMPTIED
            .notify(DisplayEmptied {
                registration,
                display,
            })
            .map_err(EntryError::Process)
    });
}

// SAFETY: The JVM binds
// `external fun activityForegrounded(registration: Long, display: Int, topPackage: String)` of
// HostedActivities.kt only to an exported symbol with this JNI name, so the entry has no safe
// form. Its (JNIEnv, jobject, long, int, String) -> void parameters match the
// `(JILjava/lang/String;)V` signature, and the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_HostedActivitiesNative_activityForegrounded")]
pub extern "system" fn activity_foregrounded(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    registration: jlong,
    display: jint,
    top_package: JString<'_>,
) {
    boundary(&mut env, |env| {
        let top_package = top_package.try_to_string(env)?;
        FOREGROUNDED
            .notify(DisplayActivityForegrounded {
                registration,
                display,
                top_package,
            })
            .map_err(EntryError::Process)
    });
}
