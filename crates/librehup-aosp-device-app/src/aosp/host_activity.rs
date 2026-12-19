// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::sync::Arc;

use jni::objects::{JObject, JValue};
use jni::refs::Global;
use jni::{Env, JValueOwned, jni_sig, jni_str};
use lavashell_aosp::{UiThread, UiThreadError};
use librehup_aosp_host::{catch_java_exception, log_warning};

use crate::aosp::text_input;

type ScreenView = Arc<Global<JObject<'static>>>;

#[derive(Debug)]
pub(crate) struct HostActivityUnavailable;

impl Display for HostActivityUnavailable {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("the host activity for the device surface is unavailable")
    }
}

impl StdError for HostActivityUnavailable {}

#[derive(Clone)]
pub(crate) struct HostActivity {
    ui_thread: UiThread,
    view: ScreenView,
}

impl HostActivity {
    pub(crate) fn new(env: &Env<'_>, view: ScreenView) -> Result<Self, UiThreadError> {
        let ui_thread = text_input::shared_ui_thread(env)?;
        Ok(Self { ui_thread, view })
    }

    pub(crate) fn set_handles_back(&self, enabled: bool) {
        let view = Arc::clone(&self.view);
        if let Err(error) = self.ui_thread.post(move |env| {
            if let Err(error) = call_set_handles_back(env, view.as_obj(), enabled) {
                log_warning("cannot update back handling on the device surface", &error);
            }
        }) {
            log_warning(
                "cannot post back handling update to the device UI thread",
                &error,
            );
        }
    }

    pub(crate) fn open_settings(&self) {
        let view = Arc::clone(&self.view);
        if let Err(error) = self.ui_thread.post(move |env| {
            if let Err(error) = call_open_settings(env, view.as_obj()) {
                log_warning("cannot open settings from the device surface", &error);
            }
        }) {
            log_warning(
                "cannot post open settings request to the device UI thread",
                &error,
            );
        }
    }

    pub(crate) fn close_host_activity(&self) {
        let view = Arc::clone(&self.view);
        if let Err(error) = self.ui_thread.post(move |env| {
            if let Err(error) = call_close_host_activity(env, view.as_obj()) {
                log_warning("cannot close host activity of the device surface", &error);
            }
        }) {
            log_warning(
                "cannot post activity close request to the device UI thread",
                &error,
            );
        }
    }
}

fn call_set_handles_back(
    env: &mut Env<'_>,
    view: &JObject<'_>,
    enabled: bool,
) -> Result<(), jni::errors::Error> {
    env.call_method(
        view,
        jni_str!("setHandlesBack"),
        jni_sig!("(Z)V"),
        &[JValue::Bool(enabled)],
    )
    .and_then(JValueOwned::v)
    .map_err(|error| catch_java_exception(env, error))
}

fn call_open_settings(env: &mut Env<'_>, view: &JObject<'_>) -> Result<(), jni::errors::Error> {
    env.call_method(view, jni_str!("openSettings"), jni_sig!("()V"), &[])
        .and_then(JValueOwned::v)
        .map_err(|error| catch_java_exception(env, error))
}

fn call_close_host_activity(
    env: &mut Env<'_>,
    view: &JObject<'_>,
) -> Result<(), jni::errors::Error> {
    env.call_method(view, jni_str!("closeHostActivity"), jni_sig!("()V"), &[])
        .and_then(JValueOwned::v)
        .map_err(|error| catch_java_exception(env, error))
}
