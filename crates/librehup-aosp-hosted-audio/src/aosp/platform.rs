// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::num::TryFromIntError;

use jni::refs::{Global, Reference};
use jni::{Env, JavaVM, bind_java_type};
use librehup_aosp_host::{
    ApplicationError, attach_until_thread_ends, call_java, load_app_class, with_application,
};
use librehup_aosp_hosted_apps::{HostedAppsGlue, PlatformBinder};
use librehup_hosted_apps::BindingId;
use librehup_hosted_audio::AudioCall;

use crate::aosp::codes::focus_code;
use crate::aosp::parcels::{AudioCapabilitiesParcel, CapabilityCodes};
use crate::aosp::{RingMemoryTooLarge, memory_bytes};

bind_java_type! {
    HostedAppsAudio => org.halogenos.librehup.HostedAppsAudio,
    type_map = {
        AudioCapabilitiesParcel => org.halogenos.librehup.projected.contract.AudioCapabilitiesParcel,
        HostedAppsGlue => org.halogenos.librehup.HostedApps,
    },
    hooks {
        load_class = |env, _loader_context, _initialize| {
            load_app_class(env, &HostedAppsAudio::class_name())
        },
    },
    constructors {
        fn new(apps: HostedAppsGlue),
    },
    methods {
        fn offer_audio(binding: jlong, capabilities: AudioCapabilitiesParcel),
        fn set_audio_focus(binding: jlong, focus: jbyte),
        fn withdraw_audio(binding: jlong),
        fn emit_ring(binding: jlong, stream: jlong, memory_bytes: jint),
    },
}

pub struct PlatformAudio {
    vm: JavaVM,
    glue: Global<HostedAppsAudio<'static>>,
}

impl PlatformAudio {
    /// # Errors
    /// Returns an error before the application is registered, or the failed JNI call.
    pub fn new(binder: &PlatformBinder) -> Result<Self, ApplicationError<jni::errors::Error>> {
        with_application(|env, _context| {
            let glue = HostedAppsAudio::new(env, binder.glue())?;
            Ok(Self {
                vm: env.get_java_vm()?,
                glue: env.new_global_ref(glue)?,
            })
        })
    }

    /// # Errors
    /// Returns the failure to attach the current thread.
    pub fn attach_until_thread_ends(&self) -> jni::errors::Result<()> {
        attach_until_thread_ends(&self.vm)
    }

    /// # Errors
    /// Returns an error for a value that the contract cannot carry, or the failed Kotlin call.
    pub fn tell(&self, binding: BindingId, call: AudioCall) -> Result<(), AudioCallError> {
        let binding = binding.as_i64();
        match call {
            AudioCall::Offer(output) => {
                let capabilities = CapabilityCodes::new(output).map_err(AudioCallError::Offer)?;
                self.call(|env, glue| {
                    let capabilities = capabilities.to_parcel(env)?;
                    glue.offer_audio(env, binding, &capabilities)
                })
            }
            AudioCall::Focus(focus) => {
                self.call(|env, glue| glue.set_audio_focus(env, binding, focus_code(focus)))
            }
            AudioCall::Withdraw => self.call(|env, glue| glue.withdraw_audio(env, binding)),
            AudioCall::Ring { stream, size } => {
                let bytes = memory_bytes(size).map_err(AudioCallError::RingMemory)?;
                self.call(|env, glue| glue.emit_ring(env, binding, stream.as_i64(), bytes))
            }
        }
    }

    fn call(
        &self,
        call: impl FnOnce(&mut Env<'_>, &HostedAppsAudio<'static>) -> jni::errors::Result<()>,
    ) -> Result<(), AudioCallError> {
        call_java(&self.vm, |env| call(env, &self.glue)).map_err(AudioCallError::Kotlin)
    }
}

#[derive(Debug)]
pub enum AudioCallError {
    Offer(TryFromIntError),
    RingMemory(RingMemoryTooLarge),
    Kotlin(jni::errors::Error),
}

impl Display for AudioCallError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Offer(_) => "the formats of the audio channel do not fit the contract",
            Self::RingMemory(_) => "cannot make the shared memory of the ring",
            Self::Kotlin(_) => "the Kotlin call for the hosted app audio failed",
        })
    }
}

impl StdError for AudioCallError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Offer(error) => Some(error),
            Self::RingMemory(error) => Some(error),
            Self::Kotlin(error) => Some(error),
        }
    }
}
