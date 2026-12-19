// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::convert::Infallible;

use jni::EnvUnowned;
use jni::objects::{IntoAuto, JObject, JObjectArray, JString};
use librehup_aosp_host::{AlreadyRegistered, EntryError, NotRegistered, Observer, boundary};
use librehup_notifications::{DeviceNotificationChange, NotificationKey};

use crate::aosp::bridge::{CarNotificationPayloadGlue, read_payload};

static MAILBOX: Observer<DeviceNotificationChange> =
    Observer::new("the car notifications of the device");

/// # Errors
/// Returns an error when a mailbox is already registered.
pub fn observe(
    post: impl Fn(DeviceNotificationChange) + Send + Sync + 'static,
) -> Result<(), AlreadyRegistered> {
    MAILBOX.register(post)
}

fn post(change: DeviceNotificationChange) {
    match MAILBOX.notify(change) {
        Ok(()) | Err(NotRegistered { .. }) => {}
    }
}

// SAFETY: This uniquely exports NativeEntry.carNotificationAccessChanged with the JNI
// (JNIEnv, jobject) -> void signature; safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_carNotificationAccessChanged")]
pub extern "system" fn car_notification_access_changed(mut env: EnvUnowned<'_>, _: JObject<'_>) {
    boundary(&mut env, |_env| {
        post(DeviceNotificationChange::AccessChanged);
        Ok::<(), EntryError<Infallible>>(())
    });
}

// SAFETY: This uniquely exports NativeEntry.carNotificationListenerConnected with the JNI
// (JNIEnv, jobject) -> void signature; safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_carNotificationListenerConnected")]
pub extern "system" fn car_notification_listener_connected(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
) {
    boundary(&mut env, |_env| {
        post(DeviceNotificationChange::Connected);
        Ok::<(), EntryError<Infallible>>(())
    });
}

// SAFETY: This uniquely exports NativeEntry.carNotificationListenerDisconnected with the JNI
// (JNIEnv, jobject) -> void signature; safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_carNotificationListenerDisconnected")]
pub extern "system" fn car_notification_listener_disconnected(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
) {
    boundary(&mut env, |_env| {
        post(DeviceNotificationChange::Disconnected);
        Ok::<(), EntryError<Infallible>>(())
    });
}

// SAFETY: This uniquely exports NativeEntry.carNotificationsSnapshot with the JNI
// (JNIEnv, jobject, CarNotificationPayload[]) -> void signature; safe JNI wrappers preserve that
// ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_carNotificationsSnapshot")]
pub extern "system" fn car_notifications_snapshot(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    notifications: JObjectArray<'_, JObject<'_>>,
) {
    boundary(&mut env, |env| {
        let len = notifications.len(env)?;
        let mut items = Vec::with_capacity(len);
        for index in 0..len {
            let entry = notifications.get_element(env, index)?.auto();
            if entry.is_null() {
                continue;
            }
            let payload = env.as_cast::<CarNotificationPayloadGlue>(&entry)?;
            items.push(read_payload(env, &payload)?);
        }
        post(DeviceNotificationChange::Snapshot(items));
        Ok::<(), EntryError<Infallible>>(())
    });
}

// SAFETY: This uniquely exports NativeEntry.carNotificationPosted with the JNI
// (JNIEnv, jobject, CarNotificationPayload) -> void signature; safe JNI wrappers preserve that
// ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_carNotificationPosted")]
pub extern "system" fn car_notification_posted(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    notification: JObject<'_>,
) {
    boundary(&mut env, |env| {
        if notification.is_null() {
            return Ok(());
        }
        let payload = env.as_cast::<CarNotificationPayloadGlue>(&notification)?;
        let parsed = read_payload(env, &payload)?;
        post(DeviceNotificationChange::Posted(parsed));
        Ok::<(), EntryError<Infallible>>(())
    });
}

// SAFETY: This uniquely exports NativeEntry.carNotificationRemoved with the JNI
// (JNIEnv, jobject, String) -> void signature; safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_carNotificationRemoved")]
pub extern "system" fn car_notification_removed(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    key: JString<'_>,
) {
    boundary(&mut env, |env| {
        let key = NotificationKey::new(key.try_to_string(env)?);
        post(DeviceNotificationChange::Removed(key));
        Ok::<(), EntryError<Infallible>>(())
    });
}
