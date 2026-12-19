// SPDX-License-Identifier: GPL-3.0-only
#[cfg(any(target_os = "android", test))]
mod actor;
#[cfg(target_os = "android")]
mod aosp;
#[cfg(target_os = "android")]
mod aosp_log;
#[cfg(target_os = "android")]
pub mod clock;
pub mod launcher;
#[cfg(any(target_os = "android", test))]
mod log_entry;
mod observer;
mod priority;
#[cfg(any(target_os = "android", test))]
mod process;
mod reply;
mod worker;

pub use observer::{AlreadyRegistered, NotRegistered, Observer};
pub use reply::{Reply, ask};
pub use worker::{WorkerStopped, worker_result};

#[cfg(target_os = "android")]
pub use aosp::{
    ApplicationError, JavaException, application_context, attach_until_thread_ends, boundary,
    call_java, catch_java_exception, java_vm, load_app_class, register_application_context,
    with_application,
};
#[cfg(target_os = "android")]
pub use aosp_log::{
    LogError, TAG as LOG_TAG, forward_log_records, log_warning, record_panics, write as write_log,
};
pub use priority::Priority;
#[cfg(any(target_os = "android", test))]
pub use process::{EntryError, PlatformCall, enter};

#[cfg(target_os = "android")]
#[must_use]
pub fn jni_version() -> i32 {
    jni::sys::JNI_VERSION_1_6
}

#[cfg(target_os = "android")]
#[must_use]
pub fn jni_error() -> i32 {
    jni::sys::JNI_ERR
}

pub trait Handler<C> {
    type Output;
    type Error;

    /// # Errors
    /// Returns the failure produced while handling the call.
    fn handle(&mut self, call: C) -> Result<Self::Output, Self::Error>;
}

#[cfg(test)]
mod tests {
    use std::convert::Infallible;

    use super::{Handler, launcher::Lifecycle};

    #[derive(Debug, PartialEq, Eq)]
    struct NetworkHandle(u64);

    struct Platform;

    impl Handler<Lifecycle> for Platform {
        type Output = Lifecycle;
        type Error = Infallible;

        fn handle(&mut self, call: Lifecycle) -> Result<Self::Output, Self::Error> {
            Ok(call)
        }
    }

    impl Handler<NetworkHandle> for Platform {
        type Output = NetworkHandle;
        type Error = Infallible;

        fn handle(&mut self, call: NetworkHandle) -> Result<Self::Output, Self::Error> {
            Ok(call)
        }
    }

    #[test]
    fn routes_each_value_to_its_typed_handler() {
        let mut platform = Platform;

        assert_eq!(platform.handle(Lifecycle::Created), Ok(Lifecycle::Created));
        assert_eq!(platform.handle(NetworkHandle(42)), Ok(NetworkHandle(42)));
        assert_eq!(
            platform.handle(Lifecycle::Destroyed),
            Ok(Lifecycle::Destroyed)
        );
    }

    #[derive(Debug, PartialEq, Eq)]
    enum Failure {
        Refused,
    }

    struct Refusing;

    impl Handler<Lifecycle> for Refusing {
        type Output = ();
        type Error = Failure;

        fn handle(&mut self, _call: Lifecycle) -> Result<Self::Output, Self::Error> {
            Err(Failure::Refused)
        }
    }

    #[test]
    fn returns_the_handlers_typed_failure() {
        let mut refusing = Refusing;

        assert_eq!(refusing.handle(Lifecycle::Created), Err(Failure::Refused));
    }
}
