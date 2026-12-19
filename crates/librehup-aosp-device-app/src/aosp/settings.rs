// SPDX-License-Identifier: GPL-3.0-only
use jni::objects::{JObject, JValue};
use jni::strings::JNIStr;
use jni::{Env, jni_sig, jni_str};

use crate::aosp::constants;
use crate::aosp::java::JavaError;

const PACKAGE_SCHEME: &str = "package";
const AUTO_RELOCK: &JNIStr = jni_str!("org.halogenos.librehup.AutoRelock");

pub(crate) fn open_bluetooth_settings() -> Result<(), JavaError> {
    open_settings_page(constants::ACTION_BLUETOOTH_SETTINGS)
}

pub(crate) fn open_vpn_settings() -> Result<(), JavaError> {
    open_settings_page(constants::ACTION_VPN_SETTINGS).or_else(|no_vpn_settings_page| {
        librehup_aosp_host::log_warning(
            "no page opens the VPN settings, so the settings app opens instead",
            &no_vpn_settings_page,
        );
        open_settings_page(constants::ACTION_SETTINGS)
    })
}

fn open_settings_page(action: &str) -> Result<(), JavaError> {
    Ok(librehup_aosp_host::with_application(|env, context| {
        let action = env.new_string(action)?;
        let intent = env.new_object(
            jni_str!("android/content/Intent"),
            jni_sig!("(Ljava/lang/String;)V"),
            &[JValue::Object(&action)],
        )?;
        start_activity(env, context, &intent)
    })?)
}

pub(crate) fn open_app_settings() -> Result<(), JavaError> {
    Ok(librehup_aosp_host::with_application(|env, context| {
        let action = env.new_string(constants::ACTION_APPLICATION_DETAILS_SETTINGS)?;
        let scheme = env.new_string(PACKAGE_SCHEME)?;
        let package = env
            .call_method(
                context,
                jni_str!("getPackageName"),
                jni_sig!("()Ljava/lang/String;"),
                &[],
            )?
            .l()?;
        let data = env
            .call_static_method(
                jni_str!("android/net/Uri"),
                jni_str!("fromParts"),
                jni_sig!(
                    "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)Landroid/net/Uri;"
                ),
                &[
                    JValue::Object(&scheme),
                    JValue::Object(&package),
                    JValue::Object(&JObject::null()),
                ],
            )?
            .l()?;
        let intent = env.new_object(
            jni_str!("android/content/Intent"),
            jni_sig!("(Ljava/lang/String;Landroid/net/Uri;)V"),
            &[JValue::Object(&action), JValue::Object(&data)],
        )?;
        start_activity(env, context, &intent)
    })?)
}

pub(crate) fn set_relock_armed(armed: bool) -> Result<(), JavaError> {
    Ok(librehup_aosp_host::with_application(|env, context| {
        let class = librehup_aosp_host::load_app_class(env, AUTO_RELOCK)?;
        env.call_static_method(
            &class,
            jni_str!("setRelockArmed"),
            jni_sig!("(Landroid/content/Context;Z)V"),
            &[JValue::Object(context), JValue::Bool(armed)],
        )
        .map_err(|error| librehup_aosp_host::catch_java_exception(env, error))?
        .v()
    })?)
}

fn start_activity(
    env: &mut Env<'_>,
    context: &JObject<'static>,
    intent: &JObject<'_>,
) -> jni::errors::Result<()> {
    let _same_intent = env.call_method(
        intent,
        jni_str!("addFlags"),
        jni_sig!("(I)Landroid/content/Intent;"),
        &[JValue::Int(constants::FLAG_ACTIVITY_NEW_TASK)],
    )?;
    let _void = env
        .call_method(
            context,
            jni_str!("startActivity"),
            jni_sig!("(Landroid/content/Intent;)V"),
            &[JValue::Object(intent)],
        )
        .map_err(|error| librehup_aosp_host::catch_java_exception(env, error))?;
    Ok(())
}
