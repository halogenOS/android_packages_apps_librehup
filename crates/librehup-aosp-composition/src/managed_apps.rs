// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::num::NonZeroU32;

use jni::objects::IntoAuto;
use jni::refs::Reference;
use jni::sys::jint;
use jni::{Env, bind_java_type};
use librehup_aosp_host::{
    ApplicationError, catch_java_exception, load_app_class, with_application,
};
use librehup_aosp_permissions::current_abilities;
use librehup_hosted_apps::ServiceName;
use librehup_settings_core::{AppAccessKey, ManagedApp, ManagedAppIcon, deduplicate_managed_apps};
use librehup_shell_model::ProviderId;

const KIND_PACKAGE: jint = 0;
const KIND_PROVIDER: jint = 1;

bind_java_type! {
    Context => android.content.Context,
}

bind_java_type! {
    ActivityIcon => org.halogenos.librehup.ActivityIcon,
    hooks {
        load_class = |env, _loader_context, _initialize| {
            load_app_class(env, &ActivityIcon::class_name())
        },
    },
    methods {
        fn get_png() -> jbyte[],
        fn get_width() -> jint,
        fn get_height() -> jint,
    },
}

bind_java_type! {
    ManagedAppEntry => org.halogenos.librehup.ManagedAppEntry,
    type_map = {
        ActivityIcon => org.halogenos.librehup.ActivityIcon,
    },
    hooks {
        load_class = |env, _loader_context, _initialize| {
            load_app_class(env, &ManagedAppEntry::class_name())
        },
    },
    methods {
        fn get_kind() -> jint,
        fn get_package_name() -> JString,
        fn get_service_name() -> JString,
        fn get_label() -> JString,
        fn get_icon() -> ActivityIcon,
    },
}

bind_java_type! {
    ManagedAppsCatalog => org.halogenos.librehup.ManagedAppsCatalog,
    type_map = {
        Context => android.content.Context,
        ManagedAppEntry => org.halogenos.librehup.ManagedAppEntry,
    },
    hooks {
        load_class = |env, _loader_context, _initialize| {
            load_app_class(env, &ManagedAppsCatalog::class_name())
        },
    },
    methods {
        static fn shared(context: Context) -> ManagedAppsCatalog,
        fn list_all(include_hosted_activities: jboolean) -> ManagedAppEntry[],
    },
}

pub(crate) fn list_managed_apps() -> Result<Vec<ManagedApp>, ManagedAppsError> {
    let abilities = current_abilities().map_err(ManagedAppsError::Abilities)?;
    let listed = with_application(|env, context| {
        let context = env.as_cast::<Context>(context)?;
        caught(env, |env| {
            let catalog = ManagedAppsCatalog::shared(env, &context)?.auto();
            let entries = catalog.list_all(env, abilities.hosted_display)?.auto();
            let mut apps = Vec::new();
            for index in 0..entries.len(env)? {
                let entry = entries.get_element(env, index)?.auto();
                if let Some(app) = read_entry(env, &entry)? {
                    apps.push(app);
                }
            }
            Ok(apps)
        })
    })
    .map_err(ManagedAppsError::Query)?;
    Ok(deduplicate_managed_apps(listed))
}

fn caught<'local, T>(
    env: &mut Env<'local>,
    call: impl FnOnce(&mut Env<'local>) -> jni::errors::Result<T>,
) -> jni::errors::Result<T> {
    call(env).map_err(|error| catch_java_exception(env, error))
}

fn read_entry(
    env: &mut Env<'_>,
    entry: &ManagedAppEntry<'_>,
) -> jni::errors::Result<Option<ManagedApp>> {
    let kind = entry.get_kind(env)?;
    let package_name = entry.get_package_name(env)?.auto().try_to_string(env)?;
    let service_name = entry.get_service_name(env)?.auto().try_to_string(env)?;
    let label = entry.get_label(env)?.auto().try_to_string(env)?;
    let key = match kind {
        KIND_PACKAGE => AppAccessKey::package(package_name),
        KIND_PROVIDER => AppAccessKey::provider(ProviderId::from(&ServiceName::new(
            package_name,
            service_name,
        ))),
        _ => return Ok(None),
    };
    let icon = entry.get_icon(env)?.auto();
    let icon = if icon.is_null() {
        None
    } else {
        read_icon(env, &icon)?
    };
    Ok(Some(ManagedApp { key, label, icon }))
}

fn read_icon(
    env: &mut Env<'_>,
    icon: &ActivityIcon<'_>,
) -> jni::errors::Result<Option<ManagedAppIcon>> {
    let (Some(width), Some(height)) = (side(icon.get_width(env)?), side(icon.get_height(env)?))
    else {
        return Ok(None);
    };
    let png = icon.get_png(env)?.auto();
    if png.is_null() {
        return Ok(None);
    }
    Ok(ManagedAppIcon::new(
        env.convert_byte_array(&png)?,
        width,
        height,
    ))
}

fn side(pixels: jint) -> Option<NonZeroU32> {
    u32::try_from(pixels).ok().and_then(NonZeroU32::new)
}

#[derive(Debug)]
pub enum ManagedAppsError {
    Abilities(ApplicationError<jni::errors::Error>),
    Query(ApplicationError<jni::errors::Error>),
}

impl Display for ManagedAppsError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Abilities(_) => "cannot check whether this install hosts regular apps",
            Self::Query(_) => "cannot list installed launcher apps",
        })
    }
}

impl StdError for ManagedAppsError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Abilities(error) | Self::Query(error) => Some(error),
        }
    }
}
