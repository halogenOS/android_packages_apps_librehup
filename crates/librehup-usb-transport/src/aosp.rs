// SPDX-License-Identifier: GPL-3.0-only
use std::convert::Infallible;
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::os::fd::{FromRawFd, OwnedFd, RawFd};

use jni::EnvUnowned;
use jni::objects::JObject;
use jni::sys::jint;
use librehup_aosp_host::{EntryError, Handler, JavaException, PlatformCall, boundary, enter};

use crate::AccessoryStream;
use crate::store::AccessoryStore;

struct OpenAccessory(Result<AccessoryStream, OpenError>);
struct TakeAccessory;
struct Subscribe(Box<dyn FnMut(AccessoryOutcome) + Send>);

pub type AccessoryOutcome = Result<AccessoryStream, OpenError>;

impl PlatformCall for OpenAccessory {
    type Owner = AccessoryStore;
}

impl PlatformCall for TakeAccessory {
    type Owner = AccessoryStore;
}

impl PlatformCall for Subscribe {
    type Owner = AccessoryStore;
}

impl Handler<OpenAccessory> for AccessoryStore {
    type Output = ();
    type Error = Infallible;

    fn handle(&mut self, call: OpenAccessory) -> Result<Self::Output, Self::Error> {
        self.replace(call.0);
        Ok(())
    }
}

impl Handler<TakeAccessory> for AccessoryStore {
    type Output = Option<AccessoryOutcome>;
    type Error = Infallible;

    fn handle(&mut self, _call: TakeAccessory) -> Result<Self::Output, Self::Error> {
        Ok(self.take())
    }
}

impl Handler<Subscribe> for AccessoryStore {
    type Output = ();
    type Error = Infallible;

    fn handle(&mut self, call: Subscribe) -> Result<Self::Output, Self::Error> {
        self.subscribe(call.0);
        Ok(())
    }
}

/// # Errors
/// Returns a process actor failure.
pub fn take_accessory() -> Result<Option<AccessoryOutcome>, EntryError<Infallible>> {
    enter(TakeAccessory)
}

/// # Errors
/// Returns a process actor failure.
pub fn subscribe_accessories(
    observer: impl FnMut(AccessoryOutcome) + Send + 'static,
) -> Result<(), EntryError<Infallible>> {
    enter(Subscribe(Box::new(observer)))
}

#[derive(Debug)]
pub enum OpenError {
    InvalidDescriptor(RawFd),
    OpenFailed(JavaException),
    Unavailable,
}

impl Display for OpenError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidDescriptor(raw) => {
                write!(formatter, "invalid USB descriptor {raw}")
            }
            Self::OpenFailed(_) => formatter.write_str("the USB accessory could not be opened"),
            Self::Unavailable => {
                formatter.write_str("no descriptor was returned for the USB accessory")
            }
        }
    }
}

impl StdError for OpenError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::OpenFailed(error) => Some(error),
            Self::InvalidDescriptor(_) | Self::Unavailable => None,
        }
    }
}

fn accessory_from_raw(raw: RawFd) -> Result<AccessoryStream, OpenError> {
    if raw < 0 {
        return Err(OpenError::InvalidDescriptor(raw));
    }
    // SAFETY: The locked NDK represents descriptors as c_int, matching this JNI jint. Kotlin
    // detached this non-negative descriptor and transferred the sole owning reference for it to
    // this call; Kotlin readopts and closes it if the native entry throws before this handoff.
    let descriptor = unsafe { OwnedFd::from_raw_fd(raw) };
    Ok(AccessoryStream::from(descriptor))
}

fn deliver(env: &mut EnvUnowned<'_>, outcome: AccessoryOutcome) {
    boundary(env, |_env| enter(OpenAccessory(outcome)));
}

// SAFETY: This uniquely exports NativeEntry.usbAccessoryOpened with the JNI
// (JNIEnv, jobject, jint) -> void signature; safe wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_usbAccessoryOpened")]
pub extern "system" fn usb_accessory_opened(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    descriptor: jint,
) {
    deliver(&mut env, accessory_from_raw(descriptor));
}

// SAFETY: This uniquely exports NativeEntry.usbAccessoryUnavailable with the JNI
// (JNIEnv, jobject) -> void signature; safe wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_usbAccessoryUnavailable")]
pub extern "system" fn usb_accessory_unavailable(mut env: EnvUnowned<'_>, _: JObject<'_>) {
    deliver(&mut env, Err(OpenError::Unavailable));
}

// SAFETY: This uniquely exports NativeEntry.usbAccessoryOpenFailed with the JNI
// (JNIEnv, jobject, Throwable) -> void signature; safe wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_usbAccessoryOpenFailed")]
pub extern "system" fn usb_accessory_open_failed(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    failure: JObject<'_>,
) {
    boundary(&mut env, |env| {
        let failure = JavaException::from_throwable(env, &failure)?;
        enter(OpenAccessory(Err(OpenError::OpenFailed(failure))))
    });
}
