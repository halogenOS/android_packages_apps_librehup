// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
mod emptied;
mod field_edit;
mod listing;
mod text_fields;
mod windows;

use jni::Env;
use librehup_aosp_host::catch_java_exception;

pub use emptied::{DisplayActivityForegrounded, DisplayEmptied, observe, observe_foregrounded};
pub use listing::{ActivityIcon, ListedActivity, ListingError, launchable_activities};
pub use text_fields::{FieldReport, observe_fields};
pub use windows::{ActivityCallError, ActivityWindows, ActivityWindowsError};

fn caught<'local, T>(
    env: &mut Env<'local>,
    call: impl FnOnce(&mut Env<'local>) -> jni::errors::Result<T>,
) -> jni::errors::Result<T> {
    call(env).map_err(|error| catch_java_exception(env, error))
}
