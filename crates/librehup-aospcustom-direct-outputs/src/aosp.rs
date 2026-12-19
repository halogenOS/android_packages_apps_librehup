// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
mod mapping;

use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::io;
use std::num::TryFromIntError;
use std::os::fd::{FromRawFd, RawFd};

use jni::objects::JObject;
use jni::refs::{Global, Reference};
use jni::sys::{jint, jlong};
use jni::{Env, EnvUnowned, JavaVM, bind_java_type, jni_sig, jni_str};
use librehup_aosp_host::{
    AlreadyRegistered, ApplicationError, EntryError, NotRegistered, Observer, application_context,
    boundary, call_java, java_vm, load_app_class, log_warning, with_application,
};
use librehup_aosp_playback_capture::{
    AudioFormat, DirectOutputsApi, OutputFormatCodes, OutputFormatRefusal, other_apps_usages,
};
use librehup_hosted_audio::{VehicleAudioChannel, VehicleFormat};
use ndk::shared_memory::SharedMemory;

use crate::aosp::mapping::Mapping;
use crate::device_name::OutputDeviceName;
use crate::event::DirectOutputEvent;
use crate::header::LayoutRefusal;
use crate::outputs::StreamId;
use crate::registrations::{LiveRegistration, LiveRegistrations};
use crate::ring::DirectRing;

bind_java_type! {
    Context => android.content.Context,
}

bind_java_type! {
    DirectOutputsGlue => org.halogenos.librehup.DirectOutputs,
    type_map = {
        AudioFormat => android.media.AudioFormat,
        Context => android.content.Context,
    },
    hooks {
        load_class = |env, _loader_context, _initialize| {
            load_app_class(env, &DirectOutputsGlue::class_name())
        },
    },
    constructors {
        fn new(
            context: Context,
            registration: jlong,
            device_name: JString,
            usages: jint[],
            format: AudioFormat,
        ),
    },
    methods {
        fn register() -> bool,
        fn unregister(),
    },
}

/// # Errors
/// Returns an unavailable application or a JNI query failure.
pub fn direct_outputs_api() -> Result<DirectOutputsApi, ApplicationError<jni::errors::Error>> {
    with_application(|env, _application_context| {
        Ok(
            if found(load_app_class(env, &DirectOutputsGlue::class_name()))?
                && offers_system_methods(env)?
            {
                DirectOutputsApi::Offered
            } else {
                DirectOutputsApi::Missing
            },
        )
    })
}

fn offers_system_methods(env: &mut Env<'_>) -> jni::errors::Result<bool> {
    Ok(found(env.get_method_id(
        jni_str!("android/media/audiopolicy/AudioMix$Builder"),
        jni_str!("setPerAppDirectOutputs"),
        jni_sig!("(Z)Landroid/media/audiopolicy/AudioMix$Builder;"),
    ))? && found(env.get_method_id(
        jni_str!("android/media/audiopolicy/AudioMix$Builder"),
        jni_str!("setAppSinkDevice"),
        jni_sig!("(Ljava/lang/String;I)Landroid/media/audiopolicy/AudioMix$Builder;"),
    ))? && found(env.get_method_id(
        jni_str!("android/media/audiopolicy/AudioPolicy$Builder"),
        jni_str!("setAppSinkStreamCallback"),
        jni_sig!(
            "(Ljava/util/concurrent/Executor;Landroid/media/audiopolicy/AudioPolicy$AppSinkStreamCallback;)Landroid/media/audiopolicy/AudioPolicy$Builder;"
        ),
    ))?)
}

fn found<T>(lookup: jni::errors::Result<T>) -> jni::errors::Result<bool> {
    match lookup {
        Ok(_) => Ok(true),
        Err(
            jni::errors::Error::NoClassDefFound { .. } | jni::errors::Error::MethodNotFound { .. },
        ) => Ok(false),
        Err(error) => Err(error),
    }
}

pub type MappedOutputEvent = DirectOutputEvent<Mapping, OpenError>;

static CHANGES: Observer<MappedOutputEvent> = Observer::new("the direct outputs of device apps");

static REGISTRATIONS: LiveRegistrations = LiveRegistrations::new();

/// # Errors
/// Returns an error when an observer is already registered.
pub fn observe(
    post: impl Fn(MappedOutputEvent) + Send + Sync + 'static,
) -> Result<(), AlreadyRegistered> {
    CHANGES.register(post)
}

pub struct DirectOutputs {
    vm: JavaVM,
    glue: Global<DirectOutputsGlue<'static>>,
    registration: LiveRegistration,
}

impl DirectOutputs {
    /// # Errors
    /// Returns an error while no application is registered, for a failed Java call, and when the
    /// system refuses the registration.
    pub fn register(
        vehicle: VehicleFormat,
        channel: VehicleAudioChannel,
        device_name: &OutputDeviceName,
    ) -> Result<Self, RegisterError> {
        let (Some(vm), Some(context)) = (java_vm(), application_context()) else {
            return Err(RegisterError::NoApplication);
        };
        let codes = OutputFormatCodes::try_from(vehicle).map_err(RegisterError::Format)?;
        let registration = REGISTRATIONS.enter(channel);
        let glue = call_java(vm, |env| {
            let context = env.as_cast::<Context>(context)?;
            let device_name = env.new_string(device_name.as_str())?;
            let usages = other_apps_usages(channel);
            let usage_array = env.new_int_array(usages.len())?;
            usage_array.set_region(env, 0, usages)?;
            let format = codes.build_audio_format(env)?;
            let glue = DirectOutputsGlue::new(
                env,
                &context,
                registration.registration().number(),
                &device_name,
                &usage_array,
                &format,
            )?;
            env.new_global_ref(glue)
        })
        .map_err(RegisterError::Java)?;
        if !call_java(vm, |env| glue.register(env)).map_err(RegisterError::Java)? {
            return Err(RegisterError::Refused);
        }
        Ok(Self {
            vm: vm.clone(),
            glue,
            registration,
        })
    }
}

impl Drop for DirectOutputs {
    fn drop(&mut self) {
        if let Err(error) = call_java(&self.vm, |env| self.glue.unregister(env)) {
            log_warning(
                "cannot unregister the direct outputs of device apps",
                &error,
            );
        }
        let registration = self.registration.registration();
        let ended_below = self.registration.end();
        if let Err(error) = CHANGES.notify(DirectOutputEvent::ended(registration, ended_below)) {
            log_warning("cannot end the direct outputs of device apps", &error);
        }
    }
}

fn open_ring(raw: RawFd) -> Result<DirectRing<Mapping>, OpenError> {
    if raw < 0 {
        return Err(OpenError::InvalidDescriptor(raw));
    }
    // SAFETY: The locked NDK represents descriptors as c_int, matching this JNI jint. Kotlin
    // detached this non-negative descriptor and handed the sole owning reference for it to this
    // call, which takes it before anything else can fail.
    let memory = unsafe { SharedMemory::from_raw_fd(raw) };
    let mapping = Mapping::map(&memory)?;
    DirectRing::open(mapping).map_err(OpenError::Layout)
}

// SAFETY: This uniquely exports DirectOutputsNative.appSinkStreamOpened with the JNI
// (JNIEnv, jobject, long, int, int) -> void signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_DirectOutputsNative_appSinkStreamOpened")]
pub extern "system" fn app_sink_stream_opened(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    registration: jlong,
    stream: jint,
    ring: jint,
) {
    boundary(&mut env, |_| {
        let ring = open_ring(ring);
        let stream = StreamId::new(stream);
        REGISTRATIONS
            .find(registration)
            .map_or(Ok(()), |registration| {
                post(DirectOutputEvent::opened(registration, stream, ring))
            })
    });
}

// SAFETY: This uniquely exports DirectOutputsNative.appSinkStreamClosed with the JNI
// (JNIEnv, jobject, long, int) -> void signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_DirectOutputsNative_appSinkStreamClosed")]
pub extern "system" fn app_sink_stream_closed(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    registration: jlong,
    stream: jint,
) {
    boundary(&mut env, |_| {
        let stream = StreamId::new(stream);
        REGISTRATIONS
            .find(registration)
            .map_or(Ok(()), |registration| {
                post(DirectOutputEvent::closed(registration, stream))
            })
    });
}

fn post(event: MappedOutputEvent) -> Result<(), EntryError<NotRegistered>> {
    CHANGES.notify(event).map_err(EntryError::Process)
}

#[derive(Debug)]
pub enum OpenError {
    InvalidDescriptor(RawFd),
    Size(TryFromIntError),
    NoHeader(u64),
    Map(io::Error),
    NullMapping,
    Layout(LayoutRefusal),
}

impl Display for OpenError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidDescriptor(raw) => {
                write!(
                    formatter,
                    "the ring arrived as the invalid descriptor {raw}"
                )
            }
            Self::Size(_) => formatter
                .write_str("the size of the shared memory of the ring does not fit 64 bits"),
            Self::NoHeader(bytes) => write!(
                formatter,
                "a shared memory of {bytes} bytes cannot hold the ring header"
            ),
            Self::Map(_) => formatter.write_str("cannot map the shared memory of the ring"),
            Self::NullMapping => {
                formatter.write_str("the shared memory of the ring was mapped at null")
            }
            Self::Layout(_) => formatter.write_str("librehup does not read the ring"),
        }
    }
}

impl StdError for OpenError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Size(error) => Some(error),
            Self::Map(error) => Some(error),
            Self::Layout(refusal) => Some(refusal),
            Self::InvalidDescriptor(_) | Self::NoHeader(_) | Self::NullMapping => None,
        }
    }
}

#[derive(Debug)]
pub enum RegisterError {
    NoApplication,
    Format(OutputFormatRefusal),
    Java(jni::errors::Error),
    Refused,
}

impl Display for RegisterError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::NoApplication => "the application is not registered yet",
            Self::Format(_) => "cannot give an output the vehicle format",
            Self::Java(_) => "cannot register the direct outputs of device apps",
            Self::Refused => "the system refuses to register the direct outputs of device apps",
        })
    }
}

impl StdError for RegisterError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Format(refusal) => Some(refusal),
            Self::Java(error) => Some(error),
            Self::NoApplication | Self::Refused => None,
        }
    }
}
