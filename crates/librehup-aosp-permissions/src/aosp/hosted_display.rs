// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use jni::objects::{IntoAuto, JObject};
use jni::{Env, JValue, jni_sig, jni_str};
use librehup_aosp_host::catch_java_exception;

use crate::aosp::holds_permission;
use crate::constants;

const CAPTURE_SECURE_VIDEO_OUTPUT: &str = "android.permission.CAPTURE_SECURE_VIDEO_OUTPUT";

const HOSTED_DISPLAY_PERMISSIONS: [&str; 6] = [
    constants::CREATE_VIRTUAL_DEVICE,
    constants::ADD_TRUSTED_DISPLAY,
    constants::ADD_ALWAYS_UNLOCKED_DISPLAY,
    CAPTURE_SECURE_VIDEO_OUTPUT,
    constants::REQUEST_COMPANION_PROFILE_AUTOMOTIVE_PROJECTION,
    constants::REQUEST_COMPANION_SELF_MANAGED,
];

pub(crate) fn holds_hosted_display_rights(
    env: &mut Env<'_>,
    context: &JObject<'static>,
) -> jni::errors::Result<bool> {
    for permission in HOSTED_DISPLAY_PERMISSIONS {
        if !holds_permission(env, context, permission)? {
            return Ok(false);
        }
    }
    holds_automotive_projection_role(env, context)
}

fn holds_automotive_projection_role(
    env: &mut Env<'_>,
    context: &JObject<'static>,
) -> jni::errors::Result<bool> {
    let manager_class = env
        .find_class(jni_str!("android/app/role/RoleManager"))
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
    if manager.is_null() {
        return Ok(false);
    }
    let role = env
        .new_string(constants::AUTOMOTIVE_PROJECTION_ROLE)?
        .auto();
    env.call_method(
        &manager,
        jni_str!("isRoleHeld"),
        jni_sig!("(Ljava/lang/String;)Z"),
        &[JValue::Object(&role)],
    )
    .and_then(jni::JValueOwned::z)
    .map_err(|error| catch_java_exception(env, error))
}
