// SPDX-License-Identifier: GPL-3.0-only
use std::sync::Arc;

use jni::objects::{JObject, JObjectArray, JString};
use jni::sys::{jboolean, jfloat, jint, jlong};
use jni::{EnvUnowned, jni_str};
use librehup_aosp_host::{
    AlreadyRegistered, EntryError, JavaException, NotRegistered, Observer, boundary,
};
use librehup_hosted_apps::{
    BindingId, CallFailure, Change, HostedTrack, PendingTracks, TrackOffer, Version, WindowId,
};
use librehup_media_core::{FollowerId, MediaSessionId};
use librehup_shell_model::CardName;

use crate::aosp::BinderError;
use crate::aosp::listing::read_services;
use crate::aosp::track::read_track;

enum Posted {
    Change(Change<BinderError>),
    Track(BindingId, HostedTrack),
}

static MAILBOX: Observer<Posted> = Observer::new("the hosted apps");

/// # Errors
/// Returns an error when a mailbox is already registered.
pub fn observe(
    tracks: Arc<PendingTracks>,
    post: impl Fn(Change<BinderError>) + Send + Sync + 'static,
) -> Result<(), AlreadyRegistered> {
    MAILBOX.register(move |posted| match posted {
        Posted::Change(change) => post(change),
        Posted::Track(binding, track) => {
            if let Some(arrival) = tracks.replace(binding, track) {
                post(Change::Track(arrival));
            }
        }
    })
}

pub(super) fn post(change: Change<BinderError>) -> Result<(), EntryError<NotRegistered>> {
    notify_change(change).map_err(EntryError::Process)
}

pub(super) fn notify_change(change: Change<BinderError>) -> Result<(), NotRegistered> {
    MAILBOX.notify(Posted::Change(change))
}

// SAFETY: This uniquely exports NativeEntry.hostedAppsListed with the JNI
// (JNIEnv, jobject, ServiceInfo[], PackageManager) -> void signature; the safe JNI wrappers
// preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_hostedAppsListed")]
pub extern "system" fn hosted_apps_listed(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    services: JObjectArray<'_>,
    package_manager: JObject<'_>,
) {
    boundary(&mut env, |env| {
        post(Change::Listed(read_services(
            env,
            &services,
            &package_manager,
        )?))
    });
}

// SAFETY: This uniquely exports NativeEntry.hostedAppsChanged with the JNI
// (JNIEnv, jobject, String) -> void signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_hostedAppsChanged")]
pub extern "system" fn hosted_apps_changed(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    package: JString<'_>,
) {
    boundary(&mut env, |env| {
        post(Change::PackageChanged(package.try_to_string(env)?))
    });
}

// SAFETY: This uniquely exports NativeEntry.hostedAppConnected with the JNI
// (JNIEnv, jobject, long, int) -> void signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_hostedAppConnected")]
pub extern "system" fn hosted_app_connected(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    binding: jlong,
    version: jint,
) {
    boundary(&mut env, |_env| {
        post(Change::Connected {
            binding: BindingId::new(binding),
            version: Version::new(version),
        })
    });
}

// SAFETY: This uniquely exports NativeEntry.hostedAppAttached with the JNI
// (JNIEnv, jobject, long, boolean) -> void signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_hostedAppAttached")]
pub extern "system" fn hosted_app_attached(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    binding: jlong,
    track_offered: jboolean,
) {
    boundary(&mut env, |_env| {
        post(Change::Attached {
            binding: BindingId::new(binding),
            track: if track_offered {
                TrackOffer::Offered
            } else {
                TrackOffer::NotOffered
            },
        })
    });
}

// SAFETY: This uniquely exports NativeEntry.hostedAppDisconnected with the JNI
// (JNIEnv, jobject, long) -> void signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_hostedAppDisconnected")]
pub extern "system" fn hosted_app_disconnected(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    binding: jlong,
) {
    boundary(&mut env, |_env| {
        post(Change::Disconnected(BindingId::new(binding)))
    });
}

// SAFETY: This uniquely exports NativeEntry.hostedAppDied with the JNI
// (JNIEnv, jobject, long) -> void signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_hostedAppDied")]
pub extern "system" fn hosted_app_died(mut env: EnvUnowned<'_>, _: JObject<'_>, binding: jlong) {
    boundary(&mut env, |_env| post(Change::Died(BindingId::new(binding))));
}

// SAFETY: This uniquely exports NativeEntry.hostedAppNoBinder with the JNI
// (JNIEnv, jobject, long) -> void signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_hostedAppNoBinder")]
pub extern "system" fn hosted_app_no_binder(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    binding: jlong,
) {
    boundary(&mut env, |_env| {
        post(Change::NoBinder(BindingId::new(binding)))
    });
}

// SAFETY: This uniquely exports NativeEntry.hostedAppBindDenied with the JNI
// (JNIEnv, jobject, long) -> void signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_hostedAppBindDenied")]
pub extern "system" fn hosted_app_bind_denied(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    binding: jlong,
) {
    boundary(&mut env, |_env| {
        post(Change::BindDenied(BindingId::new(binding)))
    });
}

// SAFETY: This uniquely exports NativeEntry.hostedAppCallFailed with the JNI
// (JNIEnv, jobject, long, Throwable) -> void signature; safe wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_hostedAppCallFailed")]
pub extern "system" fn hosted_app_call_failed(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    binding: jlong,
    failure: JObject<'_>,
) {
    boundary(&mut env, |env| {
        let failure = if env.is_instance_of(&failure, jni_str!("android/os/DeadObjectException"))? {
            CallFailure::ProcessGone
        } else {
            CallFailure::Threw(BinderError::Thrown(JavaException::from_throwable(
                env, &failure,
            )?))
        };
        post(Change::CallFailed {
            binding: BindingId::new(binding),
            failure,
        })
    });
}

// SAFETY: This uniquely exports NativeEntry.hostedAppTrack with the JNI
// (JNIEnv, jobject, long, TrackParcel) -> void signature; safe wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_hostedAppTrack")]
pub extern "system" fn hosted_app_track(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    binding: jlong,
    track: JObject<'_>,
) {
    boundary(&mut env, |env| {
        let track = HostedTrack::from(read_track(env, &track)?);
        MAILBOX
            .notify(Posted::Track(BindingId::new(binding), track))
            .map_err(EntryError::Process)
    });
}

// SAFETY: This uniquely exports NativeEntry.hostedAppSessionHanded with the JNI
// (JNIEnv, jobject, long, long, long) -> void signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_hostedAppSessionHanded")]
pub extern "system" fn hosted_app_session_handed(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    binding: jlong,
    follower: jlong,
    session: jlong,
) {
    boundary(&mut env, |_env| {
        post(Change::SessionHanded {
            binding: BindingId::new(binding),
            session: MediaSessionId::new(FollowerId::new(follower), session),
        })
    });
}

// SAFETY: This uniquely exports NativeEntry.hostedAppSessionWithdrawn with the JNI
// (JNIEnv, jobject, long, long) -> void signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_hostedAppSessionWithdrawn")]
pub extern "system" fn hosted_app_session_withdrawn(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    binding: jlong,
    follower: jlong,
) {
    boundary(&mut env, |_env| {
        post(Change::SessionWithdrawn {
            binding: BindingId::new(binding),
            follower: FollowerId::new(follower),
        })
    });
}

// SAFETY: This uniquely exports NativeEntry.hostedAppCards with the JNI
// (JNIEnv, jobject, long, String[]) -> void signature; safe wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_hostedAppCards")]
pub extern "system" fn hosted_app_cards(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    binding: jlong,
    names: JObjectArray<'_, JString<'_>>,
) {
    boundary(&mut env, |env| {
        let names = (0..names.len(env)?)
            .map(|index| {
                Ok(CardName::new(
                    names.get_element(env, index)?.try_to_string(env)?,
                ))
            })
            .collect::<jni::errors::Result<_>>()?;
        post(Change::Cards {
            binding: BindingId::new(binding),
            names,
        })
    });
}

// SAFETY: This uniquely exports NativeEntry.hostedAppCardSize with the JNI
// (JNIEnv, jobject, long, int, float, float) -> void signature; safe wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_hostedAppCardSize")]
pub extern "system" fn hosted_app_card_size(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    binding: jlong,
    window: jint,
    width: jfloat,
    height: jfloat,
) {
    boundary(&mut env, |_env| {
        post(Change::CardSize {
            binding: BindingId::new(binding),
            window: WindowId::new(window),
            width,
            height,
        })
    });
}
