// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};

use jni::objects::{IntoAuto, JObject};
use jni::refs::{Global, Reference};
use jni::{EnvUnowned, JavaVM, bind_java_type};
use librehup_aosp_host::{
    AlreadyRegistered, ApplicationError, EntryError, NotRegistered, Observer, boundary, call_java,
    load_app_class, log_warning, with_application,
};
use librehup_aosp_icon_theme::{ThemedIconsError, read_launcher_themed_icons};
use librehup_settings_core::ThemedIconsReport;

bind_java_type! {
    SystemLookGlue => org.halogenos.librehup.SystemLook,
    hooks {
        load_class = |env, _loader_context, _initialize| {
            load_app_class(env, &SystemLookGlue::class_name())
        },
    },
    constructors {
        fn new(context: android.content.Context),
    },
    methods {
        fn themed_icons_provider() -> android.net.Uri,
        fn close(),
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SystemLookChange {
    Configuration,
    LauncherThemedIcons,
}

static MAILBOX: Observer<SystemLookChange> = Observer::new("the look of the device");

/// # Errors
/// Returns an error when a mailbox is already registered.
pub fn observe(
    post: impl Fn(SystemLookChange) + Send + Sync + 'static,
) -> Result<(), AlreadyRegistered> {
    MAILBOX.register(post)
}

fn post(change: SystemLookChange) -> Result<(), EntryError<NotRegistered>> {
    MAILBOX.notify(change).map_err(EntryError::Process)
}

pub struct SystemLookWatch {
    vm: JavaVM,
    glue: Global<SystemLookGlue<'static>>,
}

impl SystemLookWatch {
    /// # Errors
    /// Returns an error before the application is registered, or the failed Kotlin call.
    pub fn open() -> Result<Self, ApplicationError<jni::errors::Error>> {
        with_application(|env, context| {
            let glue = SystemLookGlue::new(env, context)?.auto();
            Ok(Self {
                vm: env.get_java_vm()?,
                glue: env.new_global_ref(&*glue)?,
            })
        })
    }

    /// # Errors
    /// Returns an error before the application is registered, or the failed call into Java or
    /// query of the home app, after which the earlier report still holds.
    pub fn read_themed_icons(
        &self,
    ) -> Result<ThemedIconsReport, ApplicationError<ThemedIconsReadError>> {
        with_application(|env, context| {
            let provider = self.glue.themed_icons_provider(env)?.auto();
            read_launcher_themed_icons(env, context, &provider).map_err(ThemedIconsReadError::Query)
        })
    }
}

#[derive(Debug)]
pub enum ThemedIconsReadError {
    Java(jni::errors::Error),
    Query(ThemedIconsError),
}

impl From<jni::errors::Error> for ThemedIconsReadError {
    fn from(error: jni::errors::Error) -> Self {
        Self::Java(error)
    }
}

impl Display for ThemedIconsReadError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Java(_) => "cannot ask Java which home app answers whether it themes app icons",
            Self::Query(_) => "cannot read whether the home app themes app icons",
        })
    }
}

impl StdError for ThemedIconsReadError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Java(error) => Some(error),
            Self::Query(error) => Some(error),
        }
    }
}

impl Drop for SystemLookWatch {
    fn drop(&mut self) {
        if let Err(error) = call_java(&self.vm, |env| self.glue.close(env)) {
            log_warning("cannot stop following the look of the device", &error);
        }
    }
}

// SAFETY: This uniquely exports NativeEntry.systemLookChanged with the JNI
// (JNIEnv, jobject) -> void signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_systemLookChanged")]
pub extern "system" fn system_look_changed(mut env: EnvUnowned<'_>, _: JObject<'_>) {
    boundary(&mut env, |_env| post(SystemLookChange::Configuration));
}

// SAFETY: This uniquely exports NativeEntry.launcherThemedIconsChanged with the JNI
// (JNIEnv, jobject) -> void signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_launcherThemedIconsChanged")]
pub extern "system" fn launcher_themed_icons_changed(mut env: EnvUnowned<'_>, _: JObject<'_>) {
    boundary(&mut env, |_env| post(SystemLookChange::LauncherThemedIcons));
}
