// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
mod bridge;
mod entries;

use jni::Env;
use librehup_aosp_host::catch_java_exception;

pub use bridge::{
    configure, dismiss, dismiss_keys, is_access_granted, open_access_settings, sync_active,
};
pub use entries::observe;

fn catching<'local, T>(
    env: &mut Env<'local>,
    call: impl FnOnce(&mut Env<'local>) -> jni::errors::Result<T>,
) -> jni::errors::Result<T> {
    call(env).map_err(|error| catch_java_exception(env, error))
}
