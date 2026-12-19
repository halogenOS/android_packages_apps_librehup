// SPDX-License-Identifier: GPL-3.0-only
use jni::EnvUnowned;
use jni::objects::{JObject, JString};
use jni::sys::{jboolean, jint, jlong};
use librehup_aosp_host::{EntryError, boundary};
use librehup_hosted_apps::{BackTaken, BindingId, Change, WindowId};

use crate::aosp::entries::{notify_change, post};
use crate::aosp::text_fields::{TextFieldError, read_text_field};

// SAFETY: This uniquely exports NativeEntry.hostedAppOpenApp with the JNI
// (JNIEnv, jobject, long, String) -> void signature; safe wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_hostedAppOpenApp")]
pub extern "system" fn hosted_app_open_app(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    binding: jlong,
    app: JString<'_>,
) {
    boundary(&mut env, |env| {
        post(Change::OpenApp {
            binding: BindingId::new(binding),
            app: app.try_to_string(env)?,
        })
    });
}

// SAFETY: This uniquely exports NativeEntry.hostedAppOpenPage with the JNI
// (JNIEnv, jobject, long, int, String) -> void signature; safe wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_hostedAppOpenPage")]
pub extern "system" fn hosted_app_open_page(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    binding: jlong,
    window: jint,
    page: JString<'_>,
) {
    boundary(&mut env, |env| {
        post(Change::OpenPage {
            binding: BindingId::new(binding),
            window: WindowId::new(window),
            page: page.try_to_string(env)?,
        })
    });
}

// SAFETY: This uniquely exports NativeEntry.hostedAppShowLauncher with the JNI
// (JNIEnv, jobject, long) -> void signature; safe wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_hostedAppShowLauncher")]
pub extern "system" fn hosted_app_show_launcher(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    binding: jlong,
) {
    boundary(&mut env, |_env| {
        post(Change::ShowLauncher(BindingId::new(binding)))
    });
}

// SAFETY: This uniquely exports NativeEntry.hostedAppRequestClose with the JNI
// (JNIEnv, jobject, long, int) -> void signature; safe wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_hostedAppRequestClose")]
pub extern "system" fn hosted_app_request_close(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    binding: jlong,
    window: jint,
) {
    boundary(&mut env, |_env| {
        post(Change::RequestClose {
            binding: BindingId::new(binding),
            window: WindowId::new(window),
        })
    });
}

// SAFETY: This uniquely exports NativeEntry.hostedAppHandlesBack with the JNI
// (JNIEnv, jobject, long, int, boolean) -> void signature; safe wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_hostedAppHandlesBack")]
pub extern "system" fn hosted_app_handles_back(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    binding: jlong,
    window: jint,
    handles: jboolean,
) {
    boundary(&mut env, |_env| {
        post(Change::HandlesBack {
            binding: BindingId::new(binding),
            window: WindowId::new(window),
            handles,
        })
    });
}

// SAFETY: This uniquely exports NativeEntry.hostedAppPassthrough with the JNI
// (JNIEnv, jobject, long, int, boolean) -> void signature; safe wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_hostedAppPassthrough")]
pub extern "system" fn hosted_app_passthrough(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    binding: jlong,
    window: jint,
    passthrough: jboolean,
) {
    boundary(&mut env, |_env| {
        post(Change::Passthrough {
            binding: BindingId::new(binding),
            window: WindowId::new(window),
            passthrough,
        })
    });
}

// SAFETY: This uniquely exports NativeEntry.hostedAppBack with the JNI
// (JNIEnv, jobject, long, int, boolean) -> void signature; safe wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_hostedAppBack")]
pub extern "system" fn hosted_app_back(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    binding: jlong,
    window: jint,
    taken: jboolean,
) {
    boundary(&mut env, |_env| {
        post(Change::BackAnswered {
            binding: BindingId::new(binding),
            window: WindowId::new(window),
            taken: if taken {
                BackTaken::ByApp
            } else {
                BackTaken::Declined
            },
        })
    });
}

// SAFETY: This uniquely exports NativeEntry.hostedAppTextField with the JNI
// (JNIEnv, jobject, long, int, TextFieldParcel) -> void signature; safe wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_hostedAppTextField")]
pub extern "system" fn hosted_app_text_field(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    binding: jlong,
    window: jint,
    field: JObject<'_>,
) {
    boundary(&mut env, |env| {
        let field = read_text_field(env, &field).map_err(EntryError::Process)?;
        notify_change(Change::TextField {
            binding: BindingId::new(binding),
            window: WindowId::new(window),
            field,
        })
        .map_err(|error| EntryError::Process(TextFieldError::Mailbox(error)))
    });
}
