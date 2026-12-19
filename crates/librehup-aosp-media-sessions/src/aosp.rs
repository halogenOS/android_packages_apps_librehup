// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
mod constants;
mod entries;
mod follower;
mod metadata;
mod picture;
mod playback;
mod source_app;

use jni::Env;
use librehup_aosp_host::catch_java_exception;

pub use entries::observe;
pub use follower::{DeviceSessionFollower, FollowerError, dispatch_media_key};
pub use source_app::read_app;

fn catching<'local, T>(
    env: &mut Env<'local>,
    call: impl FnOnce(&mut Env<'local>) -> jni::errors::Result<T>,
) -> jni::errors::Result<T> {
    call(env).map_err(|error| catch_java_exception(env, error))
}
