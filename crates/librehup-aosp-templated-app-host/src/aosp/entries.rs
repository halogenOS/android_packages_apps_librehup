// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::num::{NonZeroU32, TryFromIntError};

use jni::objects::{JByteArray, JLongArray, JObject, JString};
use jni::sys::{jboolean, jint, jlong};
use jni::{Env, EnvUnowned};
use librehup_aosp_host::{
    AlreadyRegistered, EntryError, JavaException, NotRegistered, Observer, boundary,
};
use librehup_media_core::Picture;
use librehup_templated_apps::{AlertId, ImageKey, TemplatedAppApiLevel, Toast, ToastLength};

use crate::aosp::platform::{TemplatedAppsError, TemplatedAppsHostId};
use crate::wire::{read_alert, read_listing, read_screen, read_suggestions, read_trip};
use crate::{SessionEnd, SessionToken, StartKind, StartRequestId, TemplatedAppChange, WireError};

static MAILBOX: Observer<HostedTemplatedAppChange> = Observer::new("the templated apps");

pub struct HostedTemplatedAppChange {
    pub host: TemplatedAppsHostId,
    pub change: TemplatedAppChange<TemplatedAppsError>,
}

/// # Errors
/// Returns an error when a mailbox is already registered.
pub fn observe(
    post: impl Fn(HostedTemplatedAppChange) + Send + Sync + 'static,
) -> Result<(), AlreadyRegistered> {
    MAILBOX.register(post)
}

type Entered = Result<(), EntryError<TemplatedAppEntryError>>;

fn post(host: jlong, change: TemplatedAppChange<TemplatedAppsError>) -> Entered {
    let host = TemplatedAppsHostId::of(host);
    (MAILBOX.notify(HostedTemplatedAppChange { host, change }))
        .map_err(TemplatedAppEntryError::NotObserved)
        .map_err(EntryError::Process)
}

const fn session(token: jlong) -> SessionToken {
    SessionToken::new(token)
}

fn text(env: &Env<'_>, text: &JString<'_>) -> Result<String, EntryError<TemplatedAppEntryError>> {
    text.try_to_string(env).map_err(EntryError::Jni)
}

fn post_read<T>(
    env: &Env<'_>,
    (host, token): (jlong, jlong),
    json: &JString<'_>,
    read: impl FnOnce(&str) -> Result<T, WireError>,
    change: impl FnOnce(SessionToken, T) -> TemplatedAppChange<TemplatedAppsError>,
) -> Entered {
    let session = session(token);
    post(
        host,
        match read(&text(env, json)?) {
            Ok(read) => change(session, read),
            Err(error) => TemplatedAppChange::Unreadable { session, error },
        },
    )
}

macro_rules! session_entry {
    ($export:literal, $name:ident, $change:expr) => {
        // SAFETY: This uniquely exports the NativeEntry function of the name with the JNI
        // (JNIEnv, jobject, long, long) -> void signature that NativeEntry.kt declares; the safe
        // JNI wrappers preserve that ABI.
        #[unsafe(export_name = $export)]
        pub extern "system" fn $name(
            mut env: EnvUnowned<'_>,
            _: JObject<'_>,
            host: jlong,
            token: jlong,
        ) {
            boundary(&mut env, |_env| post(host, $change(session(token))));
        }
    };
}

session_entry!(
    "Java_org_halogenos_librehup_NativeEntry_templatedAppRefused",
    templated_app_refused,
    TemplatedAppChange::Refused
);
session_entry!(
    "Java_org_halogenos_librehup_NativeEntry_templatedAppDisconnected",
    templated_app_disconnected,
    TemplatedAppChange::Disconnected
);
session_entry!(
    "Java_org_halogenos_librehup_NativeEntry_templatedAppBindingDied",
    templated_app_binding_died,
    |session| TemplatedAppChange::Ended {
        session,
        end: SessionEnd::BindingDied
    }
);
session_entry!(
    "Java_org_halogenos_librehup_NativeEntry_templatedAppNoBinder",
    templated_app_no_binder,
    |session| TemplatedAppChange::Ended {
        session,
        end: SessionEnd::NoBinder
    }
);
session_entry!(
    "Java_org_halogenos_librehup_NativeEntry_templatedAppBindRefused",
    templated_app_bind_refused,
    |session| TemplatedAppChange::Ended {
        session,
        end: SessionEnd::BindRefused
    }
);
session_entry!(
    "Java_org_halogenos_librehup_NativeEntry_templatedAppFinished",
    templated_app_finished,
    |session| TemplatedAppChange::Ended {
        session,
        end: SessionEnd::Finished
    }
);
session_entry!(
    "Java_org_halogenos_librehup_NativeEntry_templatedAppNavigationStarted",
    templated_app_navigation_started,
    TemplatedAppChange::NavigationStarted
);
session_entry!(
    "Java_org_halogenos_librehup_NativeEntry_templatedAppNavigationEnded",
    templated_app_navigation_ended,
    TemplatedAppChange::NavigationEnded
);
session_entry!(
    "Java_org_halogenos_librehup_NativeEntry_templatedAppToastEnded",
    templated_app_toast_ended,
    TemplatedAppChange::ToastEnded
);
session_entry!(
    "Java_org_halogenos_librehup_NativeEntry_templatedAppMapWanted",
    templated_app_map_wanted,
    TemplatedAppChange::MapWanted
);
session_entry!(
    "Java_org_halogenos_librehup_NativeEntry_templatedAppMapDropped",
    templated_app_map_dropped,
    TemplatedAppChange::MapDropped
);

macro_rules! start_entry {
    ($export:literal, $name:ident, $kind:expr) => {
        // SAFETY: This uniquely exports the NativeEntry function of the name with the JNI
        // (JNIEnv, jobject, long, long, long) -> void signature that NativeEntry.kt declares;
        // the safe JNI wrappers preserve that ABI.
        #[unsafe(export_name = $export)]
        pub extern "system" fn $name(
            mut env: EnvUnowned<'_>,
            _: JObject<'_>,
            host: jlong,
            token: jlong,
            request: jlong,
        ) {
            boundary(&mut env, |_env| {
                post(
                    host,
                    TemplatedAppChange::StartRequested {
                        session: session(token),
                        request: StartRequestId::new(request),
                        kind: $kind,
                    },
                )
            });
        }
    };
}

start_entry!(
    "Java_org_halogenos_librehup_NativeEntry_templatedAppNavigateRequested",
    templated_app_navigate_requested,
    StartKind::Navigate
);
start_entry!(
    "Java_org_halogenos_librehup_NativeEntry_templatedAppCallRequested",
    templated_app_call_requested,
    StartKind::Call
);
start_entry!(
    "Java_org_halogenos_librehup_NativeEntry_templatedAppOpenSelfRequested",
    templated_app_open_self_requested,
    StartKind::OpenSelf
);

macro_rules! json_entry {
    ($export:literal, $name:ident, $read:expr, $change:expr) => {
        // SAFETY: This uniquely exports the NativeEntry function of the name with the JNI
        // (JNIEnv, jobject, long, long, String) -> void signature that NativeEntry.kt declares;
        // the safe JNI wrappers preserve that ABI.
        #[unsafe(export_name = $export)]
        pub extern "system" fn $name(
            mut env: EnvUnowned<'_>,
            _: JObject<'_>,
            host: jlong,
            token: jlong,
            json: JString<'_>,
        ) {
            boundary(&mut env, |env| {
                post_read(env, (host, token), &json, $read, $change)
            });
        }
    };
}

json_entry!(
    "Java_org_halogenos_librehup_NativeEntry_templatedAppScreen",
    templated_app_screen,
    read_screen,
    |session, update| TemplatedAppChange::Screen {
        session,
        update: Box::new(update)
    }
);
json_entry!(
    "Java_org_halogenos_librehup_NativeEntry_templatedAppTrip",
    templated_app_trip,
    read_trip,
    |session, trip| TemplatedAppChange::Trip {
        session,
        trip: Box::new(trip)
    }
);
json_entry!(
    "Java_org_halogenos_librehup_NativeEntry_templatedAppAlert",
    templated_app_alert,
    read_alert,
    |session, alert| TemplatedAppChange::Alert { session, alert }
);
json_entry!(
    "Java_org_halogenos_librehup_NativeEntry_templatedAppSuggestions",
    templated_app_suggestions,
    read_suggestions,
    |session, suggestions| TemplatedAppChange::Suggestions {
        session,
        suggestions
    }
);

// SAFETY: This uniquely exports NativeEntry.templatedAppsListed with the JNI
// (JNIEnv, jobject, long, String) -> void signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_templatedAppsListed")]
pub extern "system" fn templated_apps_listed(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    host: jlong,
    json: JString<'_>,
) {
    boundary(&mut env, |env| {
        post(
            host,
            match read_listing(&text(env, &json)?) {
                Ok(apps) => TemplatedAppChange::Listed(apps),
                Err(error) => TemplatedAppChange::ListingUnreadable(error),
            },
        )
    });
}

// SAFETY: This uniquely exports NativeEntry.templatedAppsChanged with the JNI
// (JNIEnv, jobject, long, String) -> void signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_templatedAppsChanged")]
pub extern "system" fn templated_apps_changed(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    host: jlong,
    package: JString<'_>,
) {
    boundary(&mut env, |env| {
        post(
            host,
            TemplatedAppChange::PackageChanged(text(env, &package)?),
        )
    });
}

// SAFETY: This uniquely exports NativeEntry.templatedAppImage with the JNI
// (JNIEnv, jobject, long, long, byte[], int, int) -> void signature; the safe JNI wrappers
// preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_templatedAppImage")]
pub extern "system" fn templated_app_image(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    host: jlong,
    key: jlong,
    png: JByteArray<'_>,
    width: jint,
    height: jint,
) {
    boundary(&mut env, |env| {
        let side = |pixels: jint| {
            (u32::try_from(pixels).ok())
                .and_then(NonZeroU32::new)
                .ok_or(EntryError::Process(TemplatedAppEntryError::ImageSize))
        };
        let (width, height) = (side(width)?, side(height)?);
        let png = env.convert_byte_array(&png).map_err(EntryError::Jni)?;
        post(
            host,
            TemplatedAppChange::Image {
                key: ImageKey::new(key.cast_unsigned()),
                picture: Picture::new(png, width, height),
            },
        )
    });
}

// SAFETY: This uniquely exports NativeEntry.templatedAppImagesDropped with the JNI
// (JNIEnv, jobject, long, long[]) -> void signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_templatedAppImagesDropped")]
pub extern "system" fn templated_app_images_dropped(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    host: jlong,
    keys: JLongArray<'_>,
) {
    boundary(&mut env, |env| {
        let mut dropped = vec![0; keys.len(env).map_err(EntryError::Jni)?];
        keys.get_region(env, 0, &mut dropped)
            .map_err(EntryError::Jni)?;
        post(
            host,
            TemplatedAppChange::ImagesDropped(
                (dropped.into_iter())
                    .map(|key: jlong| ImageKey::new(key.cast_unsigned()))
                    .collect(),
            ),
        )
    });
}

// SAFETY: This uniquely exports NativeEntry.templatedAppHandshook with the JNI
// (JNIEnv, jobject, long, long, int) -> void signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_templatedAppHandshook")]
pub extern "system" fn templated_app_handshook(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    host: jlong,
    token: jlong,
    api_level: jint,
) {
    boundary(&mut env, |_env| {
        let api_level = u8::try_from(api_level)
            .map_err(|error| EntryError::Process(TemplatedAppEntryError::ApiLevel(error)))?;
        post(
            host,
            TemplatedAppChange::Handshook {
                session: session(token),
                api_level: TemplatedAppApiLevel::new(api_level),
            },
        )
    });
}

// SAFETY: This uniquely exports NativeEntry.templatedAppAlertDismissed with the JNI
// (JNIEnv, jobject, long, long, int) -> void signature; the safe JNI wrappers preserve that
// ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_templatedAppAlertDismissed")]
pub extern "system" fn templated_app_alert_dismissed(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    host: jlong,
    token: jlong,
    alert: jint,
) {
    boundary(&mut env, |_env| {
        post(
            host,
            TemplatedAppChange::AlertDismissed {
                session: session(token),
                alert: AlertId::new(alert),
            },
        )
    });
}

// SAFETY: This uniquely exports NativeEntry.templatedAppToast with the JNI
// (JNIEnv, jobject, long, long, String, boolean) -> void signature; the safe JNI wrappers
// preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_templatedAppToast")]
pub extern "system" fn templated_app_toast(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    host: jlong,
    token: jlong,
    toast: JString<'_>,
    long: jboolean,
) {
    boundary(&mut env, |env| {
        post(
            host,
            TemplatedAppChange::Toast {
                session: session(token),
                toast: Toast {
                    text: text(env, &toast)?,
                    length: if long {
                        ToastLength::Long
                    } else {
                        ToastLength::Short
                    },
                },
            },
        )
    });
}

// SAFETY: This uniquely exports NativeEntry.templatedAppCallFailed with the JNI
// (JNIEnv, jobject, long, long, Throwable) -> void signature; the safe JNI wrappers preserve
// that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_templatedAppCallFailed")]
pub extern "system" fn templated_app_call_failed(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    host: jlong,
    token: jlong,
    failure: JObject<'_>,
) {
    boundary(&mut env, |env| {
        let thrown = JavaException::from_throwable(env, &failure).map_err(EntryError::Jni)?;
        post(
            host,
            TemplatedAppChange::CallFailed {
                session: session(token),
                error: TemplatedAppsError::Thrown(thrown),
            },
        )
    });
}

#[derive(Debug)]
pub enum TemplatedAppEntryError {
    NotObserved(NotRegistered),
    ApiLevel(TryFromIntError),
    ImageSize,
}

impl Display for TemplatedAppEntryError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::NotObserved(_) => "nothing observes the templated apps",
            Self::ApiLevel(_) => {
                "a templated app agreed on a vehicle API level outside of 0 to 255"
            }
            Self::ImageSize => "an image of a templated app has no pixels",
        })
    }
}

impl StdError for TemplatedAppEntryError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::NotObserved(error) => Some(error),
            Self::ApiLevel(error) => Some(error),
            Self::ImageSize => None,
        }
    }
}
