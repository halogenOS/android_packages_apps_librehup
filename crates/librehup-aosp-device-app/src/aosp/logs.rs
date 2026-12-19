// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use jni::objects::JValue;
use jni::strings::JNIStr;
use jni::{jni_sig, jni_str};
use librehup_aosp_host::{catch_java_exception, load_app_class, with_application};

use crate::aosp::java::JavaError;

const SHARING_CLASS: &JNIStr = jni_str!("org.halogenos.librehup.SavedLogsSharing");

pub(crate) fn share_saved_logs() -> Result<(), JavaError> {
    with_application(|env, context| {
        let sharing = load_app_class(env, SHARING_CLASS)?;
        env.call_static_method(
            &sharing,
            jni_str!("share"),
            jni_sig!("(Landroid/content/Context;)V"),
            &[JValue::Object(context)],
        )
        .map_err(|error| catch_java_exception(env, error))?
        .v()
    })
    .map_err(JavaError::from)
}
