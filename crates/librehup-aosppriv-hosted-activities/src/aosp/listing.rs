// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::num::NonZeroU32;
use std::sync::Arc;

use jni::objects::IntoAuto;
use jni::refs::Reference;
use jni::sys::jint;
use jni::{Env, bind_java_type};
use librehup_aosp_host::{ApplicationError, load_app_class, with_application};
use librehup_shell_model::ActivityName;

use crate::aosp::caught;

bind_java_type! {
    Context => android.content.Context,
}

bind_java_type! {
    IconEntry => org.halogenos.librehup.ActivityIcon,
    hooks {
        load_class = |env, _loader_context, _initialize| {
            load_app_class(env, &IconEntry::class_name())
        },
    },
    methods {
        fn get_png() -> jbyte[],
        fn get_width() -> jint,
        fn get_height() -> jint,
    },
}

bind_java_type! {
    ActivityEntry => org.halogenos.librehup.LaunchableActivity,
    type_map = {
        IconEntry => org.halogenos.librehup.ActivityIcon,
    },
    hooks {
        load_class = |env, _loader_context, _initialize| {
            load_app_class(env, &ActivityEntry::class_name())
        },
    },
    methods {
        fn get_package_name() -> JString,
        fn get_class_name() -> JString,
        fn get_label() -> JString,
        fn get_icon() -> IconEntry,
    },
}

bind_java_type! {
    ActivityCatalog => org.halogenos.librehup.ActivityCatalog,
    type_map = {
        Context => android.content.Context,
        ActivityEntry => org.halogenos.librehup.LaunchableActivity,
    },
    hooks {
        load_class = |env, _loader_context, _initialize| {
            load_app_class(env, &ActivityCatalog::class_name())
        },
    },
    constructors {
        fn new(context: Context),
    },
    methods {
        fn launchable() -> ActivityEntry[],
    },
}

#[derive(Clone, Debug)]
pub struct ListedActivity {
    pub name: ActivityName,
    pub label: String,
    pub icon: Option<ActivityIcon>,
}

#[derive(Clone, Debug)]
pub struct ActivityIcon {
    pub png: Arc<[u8]>,
    pub width: NonZeroU32,
    pub height: NonZeroU32,
}

/// # Errors
/// Returns an error before the application is registered, or the failed Java call.
pub fn launchable_activities() -> Result<Vec<ListedActivity>, ListingError> {
    with_application(|env, context| {
        let context = env.as_cast::<Context>(context)?;
        let entries = caught(env, |env| {
            let catalog = ActivityCatalog::new(env, &context)?.auto();
            catalog.launchable(env)
        })?
        .auto();
        (0..entries.len(env)?)
            .map(|index| {
                let entry = entries.get_element(env, index)?.auto();
                read_entry(env, &entry)
            })
            .collect()
    })
    .map_err(ListingError)
}

fn read_entry(env: &mut Env<'_>, entry: &ActivityEntry<'_>) -> jni::errors::Result<ListedActivity> {
    let package = entry.get_package_name(env)?.auto().try_to_string(env)?;
    let class = entry.get_class_name(env)?.auto().try_to_string(env)?;
    let label = entry.get_label(env)?.auto().try_to_string(env)?;
    let icon = entry.get_icon(env)?.auto();
    Ok(ListedActivity {
        name: ActivityName::new(package, class),
        label,
        icon: if icon.is_null() {
            None
        } else {
            read_icon(env, &icon)?
        },
    })
}

fn read_icon(env: &mut Env<'_>, icon: &IconEntry<'_>) -> jni::errors::Result<Option<ActivityIcon>> {
    let (Some(width), Some(height)) = (side(icon.get_width(env)?), side(icon.get_height(env)?))
    else {
        return Ok(None);
    };
    let png = icon.get_png(env)?.auto();
    Ok(Some(ActivityIcon {
        png: env.convert_byte_array(&png)?.into(),
        width,
        height,
    }))
}

fn side(pixels: jint) -> Option<NonZeroU32> {
    u32::try_from(pixels).ok().and_then(NonZeroU32::new)
}

#[derive(Debug)]
pub struct ListingError(ApplicationError<jni::errors::Error>);

impl Display for ListingError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("cannot list the activities that the launcher of the device shows")
    }
}

impl StdError for ListingError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        Some(&self.0)
    }
}
