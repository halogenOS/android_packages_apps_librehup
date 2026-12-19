// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use jni::EnvUnowned;
use jni::objects::{JObject, JString};
use jni::sys::jlong;
use librehup_aosp_host::{AlreadyRegistered, EntryError, NotRegistered, Observer, boundary};
use librehup_media_core::{FollowerId, MediaSessionId, PackageName};
use librehup_media_sessions::{DeviceSessionChange, SessionTag};

use crate::aosp::metadata::read_metadata;
use crate::aosp::playback::read_playback;
use crate::aosp::source_app::read_source_app;

static MAILBOX: Observer<DeviceSessionChange> = Observer::new("the media sessions of the device");

/// # Errors
/// Returns an error when a mailbox is already registered.
pub fn observe(
    post: impl Fn(DeviceSessionChange) + Send + Sync + 'static,
) -> Result<(), AlreadyRegistered> {
    MAILBOX.register(post)
}

fn post(change: DeviceSessionChange) -> Result<(), EntryError<NotRegistered>> {
    MAILBOX.notify(change).map_err(EntryError::Process)
}

// SAFETY: This uniquely exports NativeEntry.mediaSessionFollowed with the JNI
// (JNIEnv, jobject, Context, long, long, String, String) -> void signature; the safe JNI wrappers
// preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_mediaSessionFollowed")]
pub extern "system" fn media_session_followed(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    context: JObject<'_>,
    follower: jlong,
    session: jlong,
    package: JString<'_>,
    tag: JString<'_>,
) {
    boundary(&mut env, |env| {
        let package = PackageName::new(package.try_to_string(env)?);
        let source = read_source_app(env, &context, package)?;
        post(DeviceSessionChange::Followed {
            session: session_id(follower, session),
            source,
            tag: SessionTag::new(tag.try_to_string(env)?),
        })
    });
}

// SAFETY: This uniquely exports NativeEntry.mediaSessionMetadataChanged with the JNI
// (JNIEnv, jobject, long, long, MediaMetadata) -> void signature; the safe JNI wrappers preserve
// that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_mediaSessionMetadataChanged")]
pub extern "system" fn media_session_metadata_changed(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    follower: jlong,
    session: jlong,
    metadata: JObject<'_>,
) {
    boundary(&mut env, |env| {
        post(DeviceSessionChange::Metadata {
            session: session_id(follower, session),
            metadata: read_metadata(env, &metadata)?,
        })
    });
}

// SAFETY: This uniquely exports NativeEntry.mediaSessionPlaybackChanged with the JNI
// (JNIEnv, jobject, long, long, PlaybackState) -> void signature; the safe JNI wrappers preserve
// that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_mediaSessionPlaybackChanged")]
pub extern "system" fn media_session_playback_changed(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    follower: jlong,
    session: jlong,
    state: JObject<'_>,
) {
    boundary(&mut env, |env| {
        post(DeviceSessionChange::Playback {
            session: session_id(follower, session),
            playback: read_playback(env, &state)?,
        })
    });
}

// SAFETY: This uniquely exports NativeEntry.mediaSessionEnded with the JNI
// (JNIEnv, jobject, long, long) -> void signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_mediaSessionEnded")]
pub extern "system" fn media_session_ended(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    follower: jlong,
    session: jlong,
) {
    boundary(&mut env, |_env| {
        post(DeviceSessionChange::Ended(session_id(follower, session)))
    });
}

const fn session_id(follower: jlong, session: jlong) -> MediaSessionId {
    MediaSessionId::new(FollowerId::new(follower), session)
}
