// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use jni::objects::{IntoAuto, JObject};
use jni::refs::Reference;
use jni::{Env, bind_java_type};
use librehup_aosp_host::{ApplicationError, load_app_class, with_application};
use librehup_media_core::{PackageName, SourceApp};

use crate::aosp::catching;
use crate::aosp::picture::{Bitmap, read_picture};

bind_java_type! {
    AppIdentity => org.halogenos.librehup.AppIdentity,
    type_map = {
        Bitmap => android.graphics.Bitmap,
    },
    hooks {
        load_class = |env, _loader_context, _initialize| {
            load_app_class(env, &AppIdentity::class_name())
        },
    },
    methods {
        static non_null fn label(context: android.content.Context, package_name: JString) -> JString,
        static fn icon(context: android.content.Context, package_name: JString) -> Bitmap,
    },
}

/// # Errors
/// Returns an error before the application is registered, or the failed Kotlin call.
pub fn read_app(package: PackageName) -> Result<SourceApp, ApplicationError<jni::errors::Error>> {
    with_application(|env, context| read_source_app(env, context, package))
}

pub(crate) fn read_source_app(
    env: &mut Env<'_>,
    context: &JObject<'_>,
    package: PackageName,
) -> jni::errors::Result<SourceApp> {
    let name = env.new_string(package.as_str())?.auto();
    let label = catching(env, |env| AppIdentity::label(env, context, &name))?.auto();
    let label = label.try_to_string(env)?;
    let icon = catching(env, |env| AppIdentity::icon(env, context, &name))?.auto();
    let icon = if icon.is_null() {
        None
    } else {
        read_picture(env, &icon)?
    };
    Ok(SourceApp {
        package,
        label,
        icon,
    })
}
