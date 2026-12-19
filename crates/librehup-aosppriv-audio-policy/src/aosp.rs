// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::sync::atomic::{AtomicI64, Ordering};

use jni::objects::JObject;
use jni::refs::Reference;
use jni::sys::{jboolean, jlong};
use jni::{EnvUnowned, JavaVM, bind_java_type};
use librehup_aosp_host::{
    AlreadyRegistered, EntryError, Observer, application_context, boundary, call_java, java_vm,
    load_app_class,
};
use librehup_aosp_playback_capture::{
    AudioRecord, EndedCapture, JavaGuard, OutputFormatCodes, OutputFormatRefusal, ReadSize,
    ReadStartError, RecordReading, other_apps_usages,
};
use librehup_hosted_audio::{Capture, PcmFormat, StreamId, VehicleAudioChannel};

use crate::reported_playback::ReportedPlayback;

bind_java_type! {
    Context => android.content.Context,
}

bind_java_type! {
    AudioRerouteGlue => org.halogenos.librehup.AudioReroute,
    type_map = {
        Context => android.content.Context,
        AudioRecord => android.media.AudioRecord,
    },
    hooks {
        load_class = |env, _loader_context, _initialize| {
            load_app_class(env, &AudioRerouteGlue::class_name())
        },
    },
    constructors {
        fn new(
            context: Context,
            registration: jlong,
            usages: jint[],
            sample_rate: jint,
            encoding: jint,
            channel_mask: jint,
        ),
    },
    methods {
        fn register() -> bool,
        fn record_sink() -> AudioRecord,
        fn unregister(),
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PlaybackReport {
    registration: jlong,
    playing: bool,
}

static REPORTS: Observer<PlaybackReport> =
    Observer::new("the playback of other apps into the rerouted mixes");

static NEXT_REGISTRATION: AtomicI64 = AtomicI64::new(1);

/// # Errors
/// Returns an error when an observer is already registered.
pub fn observe(
    post: impl Fn(PlaybackReport) + Send + Sync + 'static,
) -> Result<(), AlreadyRegistered> {
    REPORTS.register(post)
}

pub struct Reroute {
    _reading: RecordReading,
    _record: JavaGuard<AudioRecord<'static>>,
    _policy: JavaGuard<AudioRerouteGlue<'static>>,
    channel: VehicleAudioChannel,
    stream: StreamId,
    registration: jlong,
    playback: ReportedPlayback,
}

impl Reroute {
    /// # Errors
    /// Returns the step that failed. Whatever already started stops again before it returns.
    pub fn start(
        channel: VehicleAudioChannel,
        format: PcmFormat,
        read_size: ReadSize,
        capture: Capture,
        ended: impl FnOnce(EndedCapture) + Send + 'static,
    ) -> Result<Self, RerouteError> {
        let (Some(vm), Some(context)) = (java_vm(), application_context()) else {
            return Err(RerouteError::NoApplication);
        };
        let codes = OutputFormatCodes::try_from(format).map_err(RerouteError::Format)?;
        let registration = NEXT_REGISTRATION.fetch_add(1, Ordering::Relaxed);
        let glue = call_java(vm, |env| {
            let context = env.as_cast::<Context>(context)?;
            let usages = other_apps_usages(channel);
            let usage_array = env.new_int_array(usages.len())?;
            usage_array.set_region(env, 0, usages)?;
            let glue = AudioRerouteGlue::new(
                env,
                &context,
                registration,
                &usage_array,
                codes.sample_rate,
                codes.encoding,
                codes.channel_mask,
            )?;
            env.new_global_ref(glue)
        })
        .map_err(RerouteError::Java)?;
        if !call_java(vm, |env| glue.register(env)).map_err(RerouteError::Java)? {
            return Err(RerouteError::Refused);
        }
        let policy = JavaGuard::new(
            vm,
            glue,
            |glue, env| glue.unregister(env),
            "cannot unregister the mix that takes the audio of other apps off the device speaker",
        );
        let record = record_sink(vm, &policy)?;
        let stream = capture.stream;
        let reading = RecordReading::start(vm, &record, read_size, capture, ended)
            .map_err(RerouteError::Read)?;
        Ok(Self {
            _reading: reading,
            _record: record,
            _policy: policy,
            channel,
            stream,
            registration,
            playback: ReportedPlayback::default(),
        })
    }

    #[must_use]
    pub const fn channel(&self) -> VehicleAudioChannel {
        self.channel
    }

    #[must_use]
    pub const fn stream(&self) -> StreamId {
        self.stream
    }

    pub fn follow(&mut self, report: PlaybackReport) -> Option<bool> {
        if report.registration == self.registration {
            self.playback.report(report.playing)
        } else {
            None
        }
    }
}

fn record_sink(
    vm: &JavaVM,
    policy: &JavaGuard<AudioRerouteGlue<'static>>,
) -> Result<JavaGuard<AudioRecord<'static>>, RerouteError> {
    let record = call_java(vm, |env| {
        let record = policy.object().record_sink(env)?;
        Ok(if record.is_null() {
            None
        } else {
            Some(env.new_global_ref(record)?)
        })
    })
    .map_err(RerouteError::Record)?
    .ok_or(RerouteError::NoRecord)?;
    Ok(JavaGuard::new(
        vm,
        record,
        |record, env| record.release(env),
        "cannot release the record of the audio of other apps",
    ))
}

// SAFETY: This uniquely exports AudioRerouteNative.otherAppsPlaybackChanged with the JNI
// (JNIEnv, jobject, long, boolean) -> void signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_AudioRerouteNative_otherAppsPlaybackChanged")]
pub extern "system" fn other_apps_playback_changed(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    registration: jlong,
    playing: jboolean,
) {
    boundary(&mut env, |_env| {
        REPORTS
            .notify(PlaybackReport {
                registration,
                playing,
            })
            .map_err(EntryError::Process)
    });
}

#[derive(Debug)]
pub enum RerouteError {
    NoApplication,
    Format(OutputFormatRefusal),
    Java(jni::errors::Error),
    Refused,
    Record(jni::errors::Error),
    NoRecord,
    Read(ReadStartError),
}

impl Display for RerouteError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::NoApplication => "the application is not registered yet",
            Self::Format(_) => "cannot give the mix of other apps' audio the capture format",
            Self::Java(_) => "cannot register the mix of other apps' audio",
            Self::Refused => "the system refuses to register the mix of other apps' audio",
            Self::Record(_) => "cannot make the record of the mix of other apps' audio",
            Self::NoRecord => "the system gave no record of the mix of other apps' audio",
            Self::Read(_) => "cannot record the mix of other apps' audio",
        })
    }
}

impl StdError for RerouteError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Format(refusal) => Some(refusal),
            Self::Java(error) | Self::Record(error) => Some(error),
            Self::Read(error) => Some(error),
            Self::NoApplication | Self::Refused | Self::NoRecord => None,
        }
    }
}
