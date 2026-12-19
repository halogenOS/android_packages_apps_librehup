// SPDX-License-Identifier: GPL-3.0-only
#[cfg(target_os = "android")]
use std::convert::Infallible;

#[cfg(target_os = "android")]
use crate::{AlreadyRegistered, Handler, Observer, PlatformCall};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lifecycle {
    Created,
    Started,
    Resumed,
    Destroyed,
}

#[cfg(target_os = "android")]
static OBSERVER: Observer<Lifecycle> = Observer::new("the launcher lifecycle");

#[cfg(target_os = "android")]
#[derive(Default)]
pub struct Launcher;

#[cfg(target_os = "android")]
impl PlatformCall for Lifecycle {
    type Owner = Launcher;
}

#[cfg(target_os = "android")]
impl Handler<Lifecycle> for Launcher {
    type Output = ();
    type Error = Infallible;

    fn handle(&mut self, call: Lifecycle) -> Result<Self::Output, Self::Error> {
        let _a_lifecycle_before_the_registration_has_no_observer = OBSERVER.notify(call);
        Ok(())
    }
}

/// # Errors
/// Returns an error if an observer is already registered.
#[cfg(target_os = "android")]
pub fn observe(
    observer: impl Fn(Lifecycle) + Send + Sync + 'static,
) -> Result<(), AlreadyRegistered> {
    OBSERVER.register(observer)
}
