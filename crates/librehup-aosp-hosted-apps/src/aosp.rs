// SPDX-License-Identifier: GPL-3.0-only
mod binder;
mod constants;
mod entries;
mod listing;
mod text_fields;
mod track;
mod window_entries;
mod window_values;
mod windows;

use jni::Env;
use jni::objects::JString;
use librehup_hosted_apps::{Contract, Version};

pub use binder::{BinderError, HostedAppsGlue, PlatformBinder};
pub use entries::observe;
pub use windows::{PlatformWindows, WindowCallError};

#[must_use]
pub fn contract() -> Contract {
    Contract {
        version: Version::new(constants::CONTRACT_VERSION),
        bind_permission: constants::BIND_PERMISSION.to_owned(),
    }
}

fn optional_string(env: &Env<'_>, text: &JString<'_>) -> jni::errors::Result<Option<String>> {
    if text.is_null() {
        Ok(None)
    } else {
        text.try_to_string(env).map(Some)
    }
}
