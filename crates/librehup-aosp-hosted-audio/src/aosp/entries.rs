// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};

use jni::objects::JObject;
use jni::refs::Reference;
use jni::sys::{jboolean, jlong};
use jni::{EnvUnowned, bind_java_type};
use librehup_aosp_host::{EntryError, Reply, boundary, load_app_class};
use librehup_hosted_apps::BindingId;
use librehup_hosted_audio::{Count, MixLayer, Position, StreamCall, StreamId};

use crate::aosp::mailbox::{Call, Unrecorded, ask};
use crate::aosp::memory::{MappedRing, RingMapError};
use crate::aosp::parcels::read_format;
use crate::aosp::{RingMemoryTooLarge, memory_bytes};

bind_java_type! {
    StreamOpened => "org.halogenos.librehup.StreamOpening$Opened",
    hooks {
        load_class = |env, _loader_context, _initialize| {
            load_app_class(env, &StreamOpened::class_name())
        },
    },
    constructors {
        fn new(stream: jlong, memory_bytes: jint),
    },
}

bind_java_type! {
    StreamRefused => "org.halogenos.librehup.StreamOpening$Refused",
    hooks {
        load_class = |env, _loader_context, _initialize| {
            load_app_class(env, &StreamRefused::class_name())
        },
    },
    constructors {
        fn new(code: jbyte),
    },
}

type Entered<T> = Result<T, EntryError<AudioEntryError>>;

fn ask_recorded<T>(call: impl FnOnce(Reply<T>) -> Call) -> Entered<T> {
    ask(call).map_err(|error| EntryError::Process(AudioEntryError::Unrecorded(error)))
}

fn stream_call(stream: jlong, call: StreamCall) -> Entered<()> {
    ask_recorded(|recorded| Call::Stream {
        stream: StreamId::new(stream),
        call,
        recorded,
    })
}

// SAFETY: This uniquely exports NativeEntry.hostedAudioOpen with the JNI
// (JNIEnv, jobject, long, AudioFormatParcel, boolean) -> StreamOpening signature; the safe JNI
// wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_hostedAudioOpen")]
pub extern "system" fn hosted_audio_open<'local>(
    mut env: EnvUnowned<'local>,
    _: JObject<'local>,
    binding: jlong,
    format: JObject<'local>,
    can_background: jboolean,
) -> JObject<'local> {
    boundary(&mut env, |env| {
        let format = read_format(env, &format)?;
        let opened = ask_recorded(|answer| Call::Open {
            binding: BindingId::new(binding),
            format,
            layer: if can_background {
                MixLayer::Background
            } else {
                MixLayer::Foreground
            },
            answer,
        })?;
        Ok(match opened {
            Ok(opened) => {
                let bytes = memory_bytes(opened.size)
                    .map_err(|error| EntryError::Process(AudioEntryError::RingMemory(error)))?;
                StreamOpened::new(env, opened.stream.as_i64(), bytes)?.into()
            }
            Err(refused) => StreamRefused::new(env, refused.code())?.into(),
        })
    })
}

// SAFETY: This uniquely exports NativeEntry.hostedAudioMemory with the JNI
// (JNIEnv, jobject, long, SharedMemory) -> void signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_hostedAudioMemory")]
pub extern "system" fn hosted_audio_memory(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    stream: jlong,
    memory: JObject<'_>,
) {
    boundary(&mut env, |env| {
        let memory = MappedRing::map(env, &memory)
            .map_err(|error| EntryError::Process(AudioEntryError::Map(error)))?;
        ask_recorded(|recorded| Call::Ring {
            stream: StreamId::new(stream),
            memory,
            recorded,
        })
    });
}

// SAFETY: This uniquely exports NativeEntry.hostedAudioPlay with the JNI
// (JNIEnv, jobject, long) -> void signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_hostedAudioPlay")]
pub extern "system" fn hosted_audio_play(mut env: EnvUnowned<'_>, _: JObject<'_>, stream: jlong) {
    boundary(&mut env, |_env| stream_call(stream, StreamCall::Play));
}

// SAFETY: This uniquely exports NativeEntry.hostedAudioPause with the JNI
// (JNIEnv, jobject, long) -> void signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_hostedAudioPause")]
pub extern "system" fn hosted_audio_pause(mut env: EnvUnowned<'_>, _: JObject<'_>, stream: jlong) {
    boundary(&mut env, |_env| stream_call(stream, StreamCall::Pause));
}

// SAFETY: This uniquely exports NativeEntry.hostedAudioEnd with the JNI
// (JNIEnv, jobject, long, long) -> void signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_hostedAudioEnd")]
pub extern "system" fn hosted_audio_end(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    stream: jlong,
    position: jlong,
) {
    boundary(&mut env, |_env| {
        stream_call(stream, StreamCall::End(Position::try_from(position)))
    });
}

// SAFETY: This uniquely exports NativeEntry.hostedAudioClose with the JNI
// (JNIEnv, jobject, long) -> void signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_hostedAudioClose")]
pub extern "system" fn hosted_audio_close(mut env: EnvUnowned<'_>, _: JObject<'_>, stream: jlong) {
    boundary(&mut env, |_env| stream_call(stream, StreamCall::Close));
}

// SAFETY: This uniquely exports NativeEntry.hostedAudioCollectRings with the JNI
// (JNIEnv, jobject, long) -> void signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_hostedAudioCollectRings")]
pub extern "system" fn hosted_audio_collect_rings(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    stream: jlong,
) {
    boundary(&mut env, |_env| {
        stream_call(stream, StreamCall::CollectRings)
    });
}

// SAFETY: This uniquely exports NativeEntry.hostedAudioChangeFormat with the JNI
// (JNIEnv, jobject, long, long, AudioFormatParcel) -> void signature; the safe JNI wrappers
// preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_hostedAudioChangeFormat")]
pub extern "system" fn hosted_audio_change_format(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    stream: jlong,
    position: jlong,
    format: JObject<'_>,
) {
    boundary(&mut env, |env| {
        let format = read_format(env, &format)?;
        ask_recorded(|recorded| Call::ChangeFormat {
            stream: StreamId::new(stream),
            position: Position::try_from(position),
            format,
            recorded,
        })
    });
}

// SAFETY: This uniquely exports NativeEntry.hostedAudioFlush with the JNI
// (JNIEnv, jobject, long) -> long signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_hostedAudioFlush")]
pub extern "system" fn hosted_audio_flush(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    stream: jlong,
) -> jlong {
    boundary(&mut env, |_env| {
        let generation = ask_recorded(|generation| Call::Flush {
            stream: StreamId::new(stream),
            generation,
        })?;
        generation
            .map(Count::stored)
            .ok_or(EntryError::Process(AudioEntryError::StreamEnded))
    })
}

#[derive(Debug)]
pub(crate) enum AudioEntryError {
    Unrecorded(Unrecorded),
    Map(RingMapError),
    RingMemory(RingMemoryTooLarge),
    StreamEnded,
}

impl Display for AudioEntryError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Unrecorded(_) => "the call of the app to its audio was not recorded",
            Self::Map(_) => "cannot map the ring of the stream",
            Self::RingMemory(_) => "cannot make the shared memory of the ring",
            Self::StreamEnded => "the stream ended",
        })
    }
}

impl StdError for AudioEntryError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Unrecorded(error) => Some(error),
            Self::Map(error) => Some(error),
            Self::RingMemory(error) => Some(error),
            Self::StreamEnded => None,
        }
    }
}
