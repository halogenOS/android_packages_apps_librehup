// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use jni::objects::JObject;
use jni::refs::{Global, Reference};
use jni::{Env, JavaVM, bind_java_type};
use librehup_aosp_host::{call_java, load_app_class, log_warning};

bind_java_type! {
    pub(crate) CaptureConsentScreen => org.halogenos.librehup.CaptureConsent,
    hooks {
        load_class = |env, _loader_context, _initialize| {
            load_app_class(env, &CaptureConsentScreen::class_name())
        },
    },
    methods {
        fn ask_projection(),
        fn open_app_settings(),
        fn close(),
    },
}

bind_java_type! {
    AppContext => android.content.Context,
    methods {
        fn get_system_service(name: JString) -> JObject,
    },
}

bind_java_type! {
    pub(crate) Intent => android.content.Intent,
}

bind_java_type! {
    pub(crate) MediaProjectionManager => android.media.projection.MediaProjectionManager,
    type_map = {
        Intent => android.content.Intent,
        MediaProjection => android.media.projection.MediaProjection,
    },
    methods {
        fn get_media_projection(result_code: jint, result_data: Intent) -> MediaProjection,
    },
}

bind_java_type! {
    pub(crate) MediaProjection => android.media.projection.MediaProjection,
    methods {
        fn stop(),
    },
}

bind_java_type! {
    pub(crate) CaptureConfiguration => android.media.AudioPlaybackCaptureConfiguration,
}

bind_java_type! {
    pub(crate) CaptureConfigurationBuilder => "android.media.AudioPlaybackCaptureConfiguration$Builder",
    type_map = {
        CaptureConfiguration => android.media.AudioPlaybackCaptureConfiguration,
        MediaProjection => android.media.projection.MediaProjection,
    },
    constructors {
        fn new(projection: MediaProjection),
    },
    methods {
        non_null fn add_matching_usage(usage: jint) -> CaptureConfigurationBuilder,
        non_null fn build() -> CaptureConfiguration,
    },
}

bind_java_type! {
    pub AudioFormat => android.media.AudioFormat,
}

bind_java_type! {
    pub(crate) AudioFormatBuilder => "android.media.AudioFormat$Builder",
    type_map = {
        AudioFormat => android.media.AudioFormat,
    },
    constructors {
        fn new(),
    },
    methods {
        non_null fn set_encoding(encoding: jint) -> AudioFormatBuilder,
        non_null fn set_sample_rate(sample_rate: jint) -> AudioFormatBuilder,
        non_null fn set_channel_mask(channel_mask: jint) -> AudioFormatBuilder,
        non_null fn build() -> AudioFormat,
    },
}

bind_java_type! {
    pub AudioRecord => android.media.AudioRecord,
    methods {
        fn start_recording(),
        fn stop(),
        fn release(),
        fn read(audio_data: jbyte[], offset_in_bytes: jint, size_in_bytes: jint) -> jint,
    },
}

bind_java_type! {
    pub(crate) AudioRecordBuilder => "android.media.AudioRecord$Builder",
    type_map = {
        AudioFormat => android.media.AudioFormat,
        AudioRecord => android.media.AudioRecord,
        CaptureConfiguration => android.media.AudioPlaybackCaptureConfiguration,
    },
    constructors {
        fn new(),
    },
    methods {
        non_null fn set_audio_format(format: AudioFormat) -> AudioRecordBuilder,
        non_null fn set_audio_playback_capture_config(config: CaptureConfiguration)
            -> AudioRecordBuilder,
        non_null fn build() -> AudioRecord,
    },
}

bind_java_type! {
    pub(crate) AudioManager => android.media.AudioManager,
    methods {
        fn get_stream_volume(stream_type: jint) -> jint,
        fn set_stream_volume(stream_type: jint, index: jint, flags: jint),
    },
}

pub(crate) fn system_service<'local, T: Reference>(
    env: &mut Env<'local>,
    context: &JObject<'_>,
    name: &str,
) -> jni::errors::Result<T::Kind<'local>> {
    let name = env.new_string(name)?;
    let service = env
        .as_cast::<AppContext>(context)?
        .get_system_service(env, &name)?;
    env.cast_local::<T>(service)
}

pub trait GlobalObject:
    Into<JObject<'static>> + AsRef<JObject<'static>> + Default + Reference + Send + Sync + 'static
{
}

impl<T> GlobalObject for T where
    T: Into<JObject<'static>>
        + AsRef<JObject<'static>>
        + Default
        + Reference
        + Send
        + Sync
        + 'static
{
}

pub struct JavaGuard<T: GlobalObject> {
    vm: JavaVM,
    object: Global<T>,
    release: fn(&T, &mut Env<'_>) -> jni::errors::Result<()>,
    failure: &'static str,
}

impl<T: GlobalObject> JavaGuard<T> {
    pub fn new(
        vm: &JavaVM,
        object: Global<T>,
        release: fn(&T, &mut Env<'_>) -> jni::errors::Result<()>,
        failure: &'static str,
    ) -> Self {
        Self {
            vm: vm.clone(),
            object,
            release,
            failure,
        }
    }

    pub const fn object(&self) -> &Global<T> {
        &self.object
    }
}

impl<T: GlobalObject> Drop for JavaGuard<T> {
    fn drop(&mut self) {
        if let Err(error) = call_java(&self.vm, |env| (self.release)(&self.object, env)) {
            log_warning(self.failure, &error);
        }
    }
}
