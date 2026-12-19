// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::num::NonZeroU32;

use jni::objects::{IntoAuto, JObjectArray, JString};
use jni::refs::Reference;
use jni::sys::jint;
use jni::{Env, bind_java_type};
use librehup_aosp_host::{ApplicationError, load_app_class, with_application};
use librehup_notifications::{
    MAX_FEED_ITEMS, MAX_ICON_BYTES, NotificationContent, NotificationContentMode, NotificationIcon,
    NotificationKey, VehicleNotification,
};

use crate::aosp::catching;

bind_java_type! {
    CarNotificationContentModeGlue => org.halogenos.librehup.CarNotificationContentMode,
    hooks {
        load_class = |env, _loader_context, _initialize| {
            load_app_class(env, &CarNotificationContentModeGlue::class_name())
        },
    },
    fields {
        static app_only {
            sig = "org.halogenos.librehup.CarNotificationContentMode",
            name = "AppOnly",
            non_null = true,
            get = app_only,
        },
        static full_content {
            sig = "org.halogenos.librehup.CarNotificationContentMode",
            name = "FullContent",
            non_null = true,
            get = full_content,
        },
    },
}

bind_java_type! {
    pub(crate) CarNotificationPayloadGlue => org.halogenos.librehup.CarNotificationPayload,
    hooks {
        load_class = |env, _loader_context, _initialize| {
            load_app_class(env, &CarNotificationPayloadGlue::class_name())
        },
    },
    methods {
        fn get_key() -> JString,
        fn get_package_name() -> JString,
        fn get_app_name() -> JString,
        fn get_posted_at_millis() -> jlong,
        fn get_has_full_content() -> jboolean,
        fn get_title() -> JString,
        fn get_text() -> JString,
        fn get_icon_png() -> jbyte[],
        fn get_icon_width() -> jint,
        fn get_icon_height() -> jint,
    },
}

bind_java_type! {
    CarNotificationsGlue => org.halogenos.librehup.CarNotifications,
    type_map = {
        CarNotificationContentModeGlue => org.halogenos.librehup.CarNotificationContentMode,
    },
    hooks {
        load_class = |env, _loader_context, _initialize| {
            load_app_class(env, &CarNotificationsGlue::class_name())
        },
    },
    methods {
        static fn configure(
            context: android.content.Context,
            active: jboolean,
            content_mode: CarNotificationContentModeGlue,
            hidden_packages: JString[],
            max_feed_items: jint,
            max_icon_bytes: jint,
        ),
        static fn sync_active(context: android.content.Context),
        static fn dismiss(key: JString),
        static fn dismiss_keys(keys: JString[]),
        static fn is_access_granted(context: android.content.Context) -> jboolean,
        static fn open_access_settings(context: android.content.Context),
    },
}

const MAX_FEED_ITEMS_JINT: jint = exact_jint(MAX_FEED_ITEMS);
const MAX_ICON_BYTES_JINT: jint = exact_jint(MAX_ICON_BYTES);

const fn exact_jint(value: usize) -> jint {
    let bytes = value.to_le_bytes();
    let mut index = 4;
    while index < bytes.len() {
        assert!(bytes[index] == 0, "notification limit exceeds jint range");
        index += 1;
    }
    let converted = jint::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    assert!(converted >= 0, "notification limit exceeds jint::MAX");
    converted
}

/// # Errors
/// Returns an error before the application is registered, or the failed Kotlin call.
pub fn configure(
    active: bool,
    mode: NotificationContentMode,
    hidden_packages: &[String],
) -> Result<(), ApplicationError<jni::errors::Error>> {
    with_application(|env, context| {
        catching(env, |env| {
            let mode = content_mode(env, mode)?.auto();
            let hidden = string_array(env, hidden_packages)?.auto();
            CarNotificationsGlue::configure(
                env,
                context,
                active,
                &mode,
                &hidden,
                MAX_FEED_ITEMS_JINT,
                MAX_ICON_BYTES_JINT,
            )
        })
    })
}

/// # Errors
/// Returns an error before the application is registered, or the failed Kotlin call.
pub fn sync_active() -> Result<(), ApplicationError<jni::errors::Error>> {
    with_application(|env, context| {
        catching(env, |env| CarNotificationsGlue::sync_active(env, context))
    })
}

/// # Errors
/// Returns an error before the application is registered, or the failed Kotlin call.
pub fn dismiss(key: &NotificationKey) -> Result<(), ApplicationError<jni::errors::Error>> {
    with_application(|env, _context| {
        catching(env, |env| {
            let key = env.new_string(key.as_str())?.auto();
            CarNotificationsGlue::dismiss(env, &key)
        })
    })
}

/// # Errors
/// Returns an error before the application is registered, or the failed Kotlin call.
pub fn dismiss_keys(keys: &[NotificationKey]) -> Result<(), ApplicationError<jni::errors::Error>> {
    if keys.is_empty() {
        return Ok(());
    }
    with_application(|env, _context| {
        catching(env, |env| {
            let key_strs: Vec<&str> = keys.iter().map(NotificationKey::as_str).collect();
            let array = string_array(env, &key_strs)?.auto();
            CarNotificationsGlue::dismiss_keys(env, &array)
        })
    })
}

/// # Errors
/// Returns an error before the application is registered, or the failed Kotlin call.
pub fn is_access_granted() -> Result<bool, ApplicationError<jni::errors::Error>> {
    with_application(|env, context| {
        catching(env, |env| {
            CarNotificationsGlue::is_access_granted(env, context)
        })
    })
}

/// # Errors
/// Returns an error before the application is registered, or the failed Kotlin call.
pub fn open_access_settings() -> Result<(), ApplicationError<jni::errors::Error>> {
    with_application(|env, context| {
        catching(env, |env| {
            CarNotificationsGlue::open_access_settings(env, context)
        })
    })
}

pub(crate) fn read_payload(
    env: &mut Env<'_>,
    payload: &CarNotificationPayloadGlue<'_>,
) -> jni::errors::Result<VehicleNotification> {
    let key = NotificationKey::new(payload.get_key(env)?.auto().try_to_string(env)?);
    let package_name = payload.get_package_name(env)?.auto().try_to_string(env)?;
    let app_name = payload.get_app_name(env)?.auto().try_to_string(env)?;
    let posted_at_millis = payload.get_posted_at_millis(env)?;
    let has_full_content = payload.get_has_full_content(env)?;
    let content = if has_full_content {
        let title = payload.get_title(env)?.auto().try_to_string(env)?;
        let text = payload.get_text(env)?.auto().try_to_string(env)?;
        NotificationContent::Full { title, text }
    } else {
        NotificationContent::AppOnly
    };
    let icon_png = payload.get_icon_png(env)?.auto();
    let icon = if icon_png.is_null() {
        None
    } else {
        let width = side(payload.get_icon_width(env)?);
        let height = side(payload.get_icon_height(env)?);
        match (width, height) {
            (Some(width), Some(height)) => {
                let bytes = env.convert_byte_array(&icon_png)?;
                NotificationIcon::new(bytes, width, height)
            }
            _ => None,
        }
    };
    Ok(VehicleNotification {
        key,
        package_name,
        app_name,
        posted_at_millis,
        content,
        icon,
        locked: false,
    })
}

fn content_mode<'local>(
    env: &mut Env<'local>,
    mode: NotificationContentMode,
) -> jni::errors::Result<CarNotificationContentModeGlue<'local>> {
    match mode {
        NotificationContentMode::AppOnly => CarNotificationContentModeGlue::app_only(env),
        NotificationContentMode::FullContent => CarNotificationContentModeGlue::full_content(env),
    }
}

fn string_array<'local>(
    env: &mut Env<'local>,
    items: &[impl AsRef<str>],
) -> jni::errors::Result<JObjectArray<'local, JString<'local>>> {
    let array = JObjectArray::<JString>::new(env, items.len(), JString::null())?;
    for (index, item) in items.iter().enumerate() {
        let value = env.new_string(item.as_ref())?.auto();
        array.set_element(env, index, &value)?;
    }
    Ok(array)
}

fn side(pixels: jint) -> Option<NonZeroU32> {
    u32::try_from(pixels).ok().and_then(NonZeroU32::new)
}
