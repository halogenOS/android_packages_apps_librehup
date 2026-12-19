// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::path::PathBuf;

use jni::objects::{JObject, JString};
use jni::{Env, jni_sig, jni_str};
use lavashell::{RunError, SetupError};
use lavashell_aosp::HostLink;
use lavashell_core::prelude::Ui;
use lavashell_runtime::App;
use lavashell_runtime::window::Window;
use librehup_aosp_host::{catch_java_exception, log_warning, with_application};

use crate::constants::HOST_PACKAGE;
use crate::screen_cache::{ScreenCacheStore, remove_screen_cache};
use crate::screen_name::ScreenName;

pub fn remove_stale_screen_cache(name: ScreenName) {
    let application_cache = match with_application(read_cache_directory) {
        Ok(application_cache) => application_cache,
        Err(error) => {
            log_warning(
                "cannot locate cache directory to remove stale screen cache",
                &error,
            );
            return;
        }
    };
    if let Err(error) = remove_screen_cache(&application_cache, name) {
        log_warning("cannot remove stale screen cache directory", &error);
    }
}

/// # Errors
/// Returns the error when the window cannot open or the run fails.
pub fn run_in_window(
    link: HostLink,
    name: ScreenName,
    title: &str,
    mut app: App,
    compose: impl FnMut(&mut Ui) + 'static,
) -> Result<(), WindowRunError> {
    app.window(Window::new(title, HOST_PACKAGE), compose)
        .map_err(WindowRunError::Open)?;
    if let Some(store) = screen_cache_store(name) {
        app = app.cache_store(store);
    }
    lavashell::run(app, link).map_err(|error| WindowRunError::Run(Box::new(error)))
}

fn screen_cache_store(name: ScreenName) -> Option<ScreenCacheStore> {
    with_application(read_cache_directory)
        .inspect_err(|error| log_warning("the screen runs without a cache store", error))
        .ok()
        .map(|application| ScreenCacheStore::new(application, name))
}

fn read_cache_directory(
    env: &mut Env<'_>,
    context: &JObject<'_>,
) -> Result<PathBuf, CacheDirectoryError> {
    read_cache_directory_raw(env, context).map_err(|error| match error {
        CacheDirectoryError::Java(error) => {
            CacheDirectoryError::Java(catch_java_exception(env, error))
        }
        other => other,
    })
}

fn read_cache_directory_raw(
    env: &mut Env<'_>,
    context: &JObject<'_>,
) -> Result<PathBuf, CacheDirectoryError> {
    let directory = env
        .call_method(
            context,
            jni_str!("getCacheDir"),
            jni_sig!("()Ljava/io/File;"),
            &[],
        )?
        .l()?;
    if directory.is_null() {
        return Err(CacheDirectoryError::MissingDirectory);
    }
    let path = env
        .call_method(
            &directory,
            jni_str!("getAbsolutePath"),
            jni_sig!("()Ljava/lang/String;"),
            &[],
        )?
        .l()?;
    if path.is_null() {
        return Err(CacheDirectoryError::EmptyPath);
    }
    let path = env.cast_local::<JString>(path)?.try_to_string(env)?;
    if path.is_empty() {
        return Err(CacheDirectoryError::EmptyPath);
    }
    Ok(PathBuf::from(path))
}

#[derive(Debug)]
enum CacheDirectoryError {
    Java(jni::errors::Error),
    MissingDirectory,
    EmptyPath,
}

impl From<jni::errors::Error> for CacheDirectoryError {
    fn from(error: jni::errors::Error) -> Self {
        Self::Java(error)
    }
}

impl Display for CacheDirectoryError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Java(_) => "cannot read the cache directory of the application",
            Self::MissingDirectory => "the application returned no cache directory",
            Self::EmptyPath => "the cache directory of the application has no path",
        })
    }
}

impl StdError for CacheDirectoryError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Java(error) => Some(error),
            Self::MissingDirectory | Self::EmptyPath => None,
        }
    }
}

#[derive(Debug)]
pub enum WindowRunError {
    Open(SetupError),
    Run(Box<RunError>),
}

impl Display for WindowRunError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Open(_) => "cannot open the window of a screen",
            Self::Run(_) => "drawing a screen failed",
        })
    }
}

impl StdError for WindowRunError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Open(error) => Some(error),
            Self::Run(error) => Some(error),
        }
    }
}
