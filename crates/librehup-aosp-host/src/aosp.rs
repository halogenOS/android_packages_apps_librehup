// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error;
use std::fmt::{Display, Formatter};

use std::sync::OnceLock;

use jni::objects::{JClass, JClassLoader, JObject, JString};
use jni::refs::{Global, LoaderContext};
use jni::strings::JNIStr;
use jni::{Env, EnvUnowned, JavaVM, jni_sig, jni_str};

use crate::aosp_log::log_warning;
use crate::launcher::Lifecycle;
use crate::process::{EntryError, enter};

static JAVA_VM: OnceLock<JavaVM> = OnceLock::new();
static APPLICATION: OnceLock<Application> = OnceLock::new();

struct Application {
    context: Global<JObject<'static>>,
    class_loader: Global<JClassLoader<'static>>,
}

#[must_use]
pub fn java_vm() -> Option<&'static JavaVM> {
    JAVA_VM.get()
}

fn remember_java_vm(env: &Env<'_>) -> jni::errors::Result<()> {
    if JAVA_VM.get().is_none() {
        let vm = env.get_java_vm()?;
        let _one_vm_per_process = JAVA_VM.get_or_init(|| vm);
    }
    Ok(())
}

#[must_use]
pub fn application_context() -> Option<&'static Global<JObject<'static>>> {
    APPLICATION.get().map(|application| &application.context)
}

/// # Errors
/// Returns an error when the class loader of `context` cannot be read or a global reference cannot
/// be created.
pub fn register_application_context(
    env: &mut Env<'_>,
    context: &JObject<'_>,
) -> jni::errors::Result<()> {
    let class_loader = env
        .call_method(
            context,
            jni_str!("getClassLoader"),
            jni_sig!("()Ljava/lang/ClassLoader;"),
            &[],
        )?
        .l()?;
    let class_loader = env.cast_local::<JClassLoader>(class_loader)?;
    remember_java_vm(env)?;
    let application = Application {
        context: env.new_global_ref(context)?,
        class_loader: env.new_global_ref(class_loader)?,
    };
    if APPLICATION.set(application).is_err() {
        log_warning(
            "cannot register the application context",
            &ApplicationRegisteredBefore,
        );
    }
    Ok(())
}

#[derive(Debug)]
struct ApplicationRegisteredBefore;

impl Display for ApplicationRegisteredBefore {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("the process registered its application context before and keeps it")
    }
}

impl Error for ApplicationRegisteredBefore {}

/// # Errors
/// Returns [`ClassNotFound`](jni::errors::Error::ClassNotFound) before the application context is
/// registered, or the failure of its class loader.
pub fn load_app_class<'local>(
    env: &mut Env<'local>,
    name: &JNIStr,
) -> jni::errors::Result<JClass<'local>> {
    let application = APPLICATION
        .get()
        .ok_or_else(|| jni::errors::Error::ClassNotFound {
            name: name.to_string(),
        })?;
    LoaderContext::Loader(&application.class_loader).load_class(env, name, false)
}

#[must_use]
pub fn catch_java_exception(env: &Env<'_>, error: jni::errors::Error) -> jni::errors::Error {
    match error {
        jni::errors::Error::JavaException => env.exception_catch().err().unwrap_or(error),
        error => error,
    }
}

/// # Errors
/// Returns thread-attachment or Java-call failures.
pub fn call_java<T>(
    vm: &JavaVM,
    call: impl FnOnce(&mut Env<'_>) -> jni::errors::Result<T>,
) -> jni::errors::Result<T> {
    vm.attach_current_thread(call)
}

/// # Errors
/// Returns the failure to attach the current thread.
pub fn attach_until_thread_ends(vm: &JavaVM) -> jni::errors::Result<()> {
    vm.attach_current_thread(|_attached| Ok(()))
}

/// # Errors
/// Returns an error before the application has been registered, or the failure of `call`.
pub fn with_application<T, E: From<jni::errors::Error>>(
    call: impl FnOnce(&mut Env<'_>, &JObject<'static>) -> Result<T, E>,
) -> Result<T, ApplicationError<E>> {
    let (Some(vm), Some(context)) = (java_vm(), application_context()) else {
        return Err(ApplicationError::Unavailable);
    };
    vm.attach_current_thread(|env| call(env, context.as_obj()))
        .map_err(ApplicationError::Call)
}

#[derive(Debug)]
pub enum ApplicationError<E> {
    Unavailable,
    Call(E),
}

impl<E> Display for ApplicationError<E> {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Unavailable => "the application is not registered yet",
            Self::Call(_) => "a call to the application failed",
        })
    }
}

impl<E: Error + 'static> Error for ApplicationError<E> {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Unavailable => None,
            Self::Call(error) => Some(error),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct JavaException {
    class_name: String,
    message: Option<String>,
}

impl JavaException {
    /// # Errors
    /// Returns JNI failures produced while reading the throwable.
    pub fn from_throwable(env: &mut Env<'_>, throwable: &JObject<'_>) -> jni::errors::Result<Self> {
        let class_name = env.get_object_class(throwable)?.get_name(env)?.to_string();
        let message = env
            .call_method(
                throwable,
                jni_str!("getMessage"),
                jni_sig!("()Ljava/lang/String;"),
                &[],
            )?
            .l()?;
        let message = if message.is_null() {
            None
        } else {
            // SAFETY: The resolved Throwable.getMessage signature returns String, and into_raw
            // transfers that live local reference without aliasing its ownership.
            Some(
                unsafe { JString::from_raw(env, message.into_raw()) }
                    .mutf8_chars(env)?
                    .to_str()
                    .into_owned(),
            )
        };
        Ok(Self {
            class_name,
            message,
        })
    }

    #[must_use]
    pub fn class_name(&self) -> &str {
        &self.class_name
    }
}

impl Display for JavaException {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.class_name)?;
        if let Some(message) = &self.message {
            write!(formatter, ": {message}")?;
        }
        Ok(())
    }
}

impl Error for JavaException {}

pub fn boundary<'local, T: Default, E: Error + 'static>(
    env: &mut EnvUnowned<'local>,
    call: impl FnOnce(&mut Env<'local>) -> Result<T, EntryError<E>>,
) -> T {
    librehup_jni_boundary::boundary(env, call)
}

// SAFETY: This uniquely exports NativeEntry.launcherCreated with the JNI
// (JNIEnv, jobject) -> void signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_launcherCreated")]
pub extern "system" fn launcher_created(mut env: EnvUnowned<'_>, _: JObject<'_>) {
    boundary(&mut env, |env| {
        remember_java_vm(env)?;
        enter(Lifecycle::Created)
    });
}

// SAFETY: The JVM binds `external fun launcherStarted()` of NativeEntry.kt only to an exported
// symbol with this JNI name, so the entry has no safe form. Its (JNIEnv, jobject) -> void
// parameters were compared with that declaration by hand, and the safe JNI wrappers keep that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_launcherStarted")]
pub extern "system" fn launcher_started(mut env: EnvUnowned<'_>, _: JObject<'_>) {
    boundary(&mut env, |_env| enter(Lifecycle::Started));
}

// SAFETY: The JVM binds `external fun launcherResumed()` of NativeEntry.kt only to an exported
// symbol with this JNI name, so the entry has no safe form. Its (JNIEnv, jobject) -> void
// parameters were compared with that declaration by hand, and the safe JNI wrappers keep that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_launcherResumed")]
pub extern "system" fn launcher_resumed(mut env: EnvUnowned<'_>, _: JObject<'_>) {
    boundary(&mut env, |_env| enter(Lifecycle::Resumed));
}

// SAFETY: This uniquely exports NativeEntry.launcherDestroyed with the JNI
// (JNIEnv, jobject) -> void signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_launcherDestroyed")]
pub extern "system" fn launcher_destroyed(mut env: EnvUnowned<'_>, _: JObject<'_>) {
    boundary(&mut env, |_env| enter(Lifecycle::Destroyed));
}
