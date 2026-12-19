// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::num::TryFromIntError;
use std::time::Duration;

use jni::refs::{Global, Reference};
use jni::sys::jlong;
use jni::{Env, JavaVM, bind_java_type};
use librehup_aosp_host::{
    ApplicationError, JavaException, call_java, load_app_class, log_warning, with_application,
};
use librehup_hosted_apps::{AppBinder, BindingId, ServiceName};
use librehup_media_core::MediaAction;

use crate::aosp::track::action_code;

bind_java_type! {
    pub HostedAppsGlue => org.halogenos.librehup.HostedApps,
    hooks {
        load_class = |env, _loader_context, _initialize| {
            load_app_class(env, &HostedAppsGlue::class_name())
        },
    },
    constructors {
        fn new(context: android.content.Context),
    },
    methods {
        fn list_apps(),
        fn bind(binding: jlong, package_name: JString, class_name: JString, pause_millis: jlong),
        fn attach(binding: jlong),
        fn control_media(binding: jlong, action: jbyte),
        fn unbind(binding: jlong),
        fn close(),
    },
}

pub struct PlatformBinder {
    vm: JavaVM,
    glue: Global<HostedAppsGlue<'static>>,
    open: bool,
}

impl PlatformBinder {
    /// # Errors
    /// Returns an error before the application is registered, or the failed Kotlin call.
    pub fn open() -> Result<Self, ApplicationError<jni::errors::Error>> {
        with_application(|env, context| {
            let glue = HostedAppsGlue::new(env, context)?;
            Ok(Self {
                vm: env.get_java_vm()?,
                glue: env.new_global_ref(glue)?,
                open: true,
            })
        })
    }

    #[must_use]
    pub const fn glue(&self) -> &Global<HostedAppsGlue<'static>> {
        &self.glue
    }

    fn call(
        &self,
        call: impl FnOnce(&mut Env<'_>, &HostedAppsGlue<'static>) -> jni::errors::Result<()>,
    ) -> Result<(), BinderError> {
        call_java(&self.vm, |env| call(env, &self.glue)).map_err(BinderError::Kotlin)
    }

    fn close_glue(&mut self) -> Result<(), BinderError> {
        self.open = false;
        self.call(|env, glue| glue.close(env))
    }
}

impl AppBinder for PlatformBinder {
    type Error = BinderError;

    fn list_apps(&mut self) -> Result<(), Self::Error> {
        self.call(|env, glue| glue.list_apps(env))
    }

    fn bind(
        &mut self,
        binding: BindingId,
        app: &ServiceName,
        pause: Duration,
    ) -> Result<(), Self::Error> {
        let pause = jlong::try_from(pause.as_millis()).map_err(BinderError::Pause)?;
        self.call(|env, glue| {
            let package = env.new_string(app.package())?;
            let class = env.new_string(app.class())?;
            glue.bind(env, binding.as_i64(), &package, &class, pause)
        })
    }

    fn attach(&mut self, binding: BindingId) -> Result<(), Self::Error> {
        self.call(|env, glue| glue.attach(env, binding.as_i64()))
    }

    fn control_media(
        &mut self,
        binding: BindingId,
        action: MediaAction,
    ) -> Result<(), Self::Error> {
        self.call(|env, glue| glue.control_media(env, binding.as_i64(), action_code(action)))
    }

    fn unbind(&mut self, binding: BindingId) -> Result<(), Self::Error> {
        self.call(|env, glue| glue.unbind(env, binding.as_i64()))
    }

    fn close(mut self) -> Result<(), Self::Error> {
        self.close_glue()
    }
}

impl Drop for PlatformBinder {
    fn drop(&mut self) {
        if self.open
            && let Err(error) = self.close_glue()
        {
            log_warning("cannot close the hosted apps", &error);
        }
    }
}

#[derive(Debug)]
pub enum BinderError {
    Pause(TryFromIntError),
    Kotlin(jni::errors::Error),
    Thrown(JavaException),
    Manifest(jni::errors::Error),
}

impl Display for BinderError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Pause(_) => "the pause before a bind does not fit a Java long",
            Self::Kotlin(_) => "the Kotlin call for the hosted apps failed",
            Self::Thrown(_) => "the call threw an exception",
            Self::Manifest(_) => "cannot read the manifest of a service",
        })
    }
}

impl StdError for BinderError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Pause(error) => Some(error),
            Self::Kotlin(error) | Self::Manifest(error) => Some(error),
            Self::Thrown(error) => Some(error),
        }
    }
}
