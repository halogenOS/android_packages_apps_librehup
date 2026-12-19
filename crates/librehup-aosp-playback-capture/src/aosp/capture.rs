// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::num::{NonZeroUsize, TryFromIntError};

use jni::JavaVM;
use jni::objects::JObject;
use jni::refs::Global;
use jni::sys::jint;
use librehup_aosp_host::{application_context, call_java, java_vm};
use librehup_aosp_service::{MediaProjectionType, ServiceTypeError};
use librehup_hosted_audio::{
    Capture, ChannelLayout, ChannelPosition, PcmFormat, SampleEncoding, VehicleAudioChannel,
};

use crate::MediaVolumeStore;
use crate::aosp::audio_format::audio_format_encoding;
use crate::aosp::consent::ProjectionConsent;
use crate::aosp::constants;
use crate::aosp::java::{
    AudioFormatBuilder, AudioRecord, AudioRecordBuilder, CaptureConfigurationBuilder, JavaGuard,
    MediaProjection, MediaProjectionManager, system_service,
};
use crate::aosp::media_volume::{SilencedMedia, VolumeError};
use crate::aosp::other_apps::other_apps_usages;
use crate::aosp::record_reading::{EndedCapture, ReadSize, ReadStartError, RecordReading};

pub struct CaptureRecord {
    record: JavaGuard<AudioRecord<'static>>,
    _projection: JavaGuard<MediaProjection<'static>>,
    _foreground: MediaProjectionType,
    application: Application,
    read_size: ReadSize,
}

pub struct PlaybackCapture<S>
where
    S: MediaVolumeStore,
    S::Error: StdError + 'static,
{
    _reading: RecordReading,
    _record: CaptureRecord,
    _media: SilencedMedia<S>,
}

#[derive(Clone, Copy)]
struct Application {
    vm: &'static JavaVM,
    context: &'static Global<JObject<'static>>,
}

impl CaptureRecord {
    /// # Errors
    /// Returns the opening step that failed.
    pub fn open(consent: ProjectionConsent, format: PcmFormat) -> Result<Self, CaptureError> {
        let (Some(vm), Some(context)) = (java_vm(), application_context()) else {
            return Err(CaptureError::NoApplication);
        };
        let record_format = RecordFormat::of(format)?;
        let read_size = ReadSize::packet(format).map_err(CaptureError::ReadSize)?;
        let foreground =
            librehup_aosp_service::add_media_projection().map_err(CaptureError::ForegroundType)?;
        let projection = start_projection(vm, context, consent)?;
        let record = build_record(vm, &projection, record_format).map_err(CaptureError::Record)?;
        Ok(Self {
            record,
            _projection: projection,
            _foreground: foreground,
            application: Application { vm, context },
            read_size,
        })
    }

    #[must_use]
    pub const fn chunk_bytes(&self) -> NonZeroUsize {
        self.read_size.chunk_bytes()
    }

    /// # Errors
    /// Returns the start step that failed.
    pub fn start<S>(
        self,
        capture: Capture,
        media_volume: S,
        ended: impl FnOnce(EndedCapture) + Send + 'static,
    ) -> Result<PlaybackCapture<S>, CaptureStartError<S::Error>>
    where
        S: MediaVolumeStore,
        S::Error: StdError + 'static,
    {
        let Application { vm, context } = self.application;
        let reading = RecordReading::start(vm, &self.record, self.read_size, capture, ended)
            .map_err(CaptureStartError::Read)?;
        let media =
            SilencedMedia::silence(vm, context, media_volume).map_err(CaptureStartError::Volume)?;
        Ok(PlaybackCapture {
            _reading: reading,
            _record: self,
            _media: media,
        })
    }
}

#[derive(Clone, Copy)]
struct RecordFormat {
    encoding: jint,
    sample_rate: jint,
    channel_mask: jint,
}

impl RecordFormat {
    fn of(format: PcmFormat) -> Result<Self, CaptureError> {
        Ok(Self {
            encoding: byte_read_encoding(format.encoding())
                .ok_or(CaptureError::Encoding(format.encoding()))?,
            sample_rate: jint::try_from(format.sample_rate()).map_err(CaptureError::SampleRate)?,
            channel_mask: input_channel_mask(format.channels())?,
        })
    }
}

const fn byte_read_encoding(encoding: SampleEncoding) -> Option<jint> {
    match encoding {
        SampleEncoding::Float => None,
        SampleEncoding::Pcm16
        | SampleEncoding::Pcm24Packed
        | SampleEncoding::Pcm32
        | SampleEncoding::Pcm8_24 => audio_format_encoding(encoding),
    }
}

const fn input_channel(position: ChannelPosition) -> Option<jint> {
    match position {
        ChannelPosition::FrontLeft => Some(constants::CHANNEL_IN_LEFT),
        ChannelPosition::FrontRight => Some(constants::CHANNEL_IN_RIGHT),
        ChannelPosition::FrontCenter => Some(constants::CHANNEL_IN_FRONT),
        ChannelPosition::BackCenter => Some(constants::CHANNEL_IN_BACK),
        ChannelPosition::LowFrequency
        | ChannelPosition::BackLeft
        | ChannelPosition::BackRight
        | ChannelPosition::FrontLeftOfCenter
        | ChannelPosition::FrontRightOfCenter
        | ChannelPosition::SideLeft
        | ChannelPosition::SideRight => None,
    }
}

fn input_channel_mask(layout: ChannelLayout) -> Result<jint, CaptureError> {
    layout
        .positions()
        .into_iter()
        .try_fold(0, |mask, position| {
            input_channel(position)
                .map(|channel| mask | channel)
                .ok_or(CaptureError::Channel(position))
        })
}

fn start_projection(
    vm: &JavaVM,
    context: &JObject<'static>,
    consent: ProjectionConsent,
) -> Result<JavaGuard<MediaProjection<'static>>, CaptureError> {
    let ProjectionConsent { result_code, data } = consent;
    let projection = call_java(vm, |env| {
        let manager = system_service::<MediaProjectionManager>(
            env,
            context,
            constants::MEDIA_PROJECTION_SERVICE,
        )?;
        let projection = manager.get_media_projection(env, result_code, &data)?;
        if projection.is_null() {
            return Ok(None);
        }
        env.new_global_ref(projection).map(Some)
    })
    .map_err(CaptureError::Projection)?
    .ok_or(CaptureError::NoProjection)?;
    Ok(JavaGuard::new(
        vm,
        projection,
        |projection, env| projection.stop(env),
        "cannot stop the media projection",
    ))
}

fn build_record(
    vm: &JavaVM,
    projection: &JavaGuard<MediaProjection<'static>>,
    format: RecordFormat,
) -> jni::errors::Result<JavaGuard<AudioRecord<'static>>> {
    let record = call_java(vm, |env| {
        let mut configuration = CaptureConfigurationBuilder::new(env, projection.object())?;
        for usage in other_apps_usages(VehicleAudioChannel::Media) {
            configuration = configuration.add_matching_usage(env, *usage)?;
        }
        let configuration = configuration.build(env)?;
        let audio_format = AudioFormatBuilder::new(env)?
            .set_encoding(env, format.encoding)?
            .set_sample_rate(env, format.sample_rate)?
            .set_channel_mask(env, format.channel_mask)?
            .build(env)?;
        let record = AudioRecordBuilder::new(env)?
            .set_audio_format(env, &audio_format)?
            .set_audio_playback_capture_config(env, &configuration)?
            .build(env)?;
        env.new_global_ref(record)
    })?;
    Ok(JavaGuard::new(
        vm,
        record,
        |record, env| record.release(env),
        "cannot release the playback capture",
    ))
}

#[derive(Debug)]
pub enum CaptureError {
    NoApplication,
    Encoding(SampleEncoding),
    SampleRate(TryFromIntError),
    Channel(ChannelPosition),
    ReadSize(TryFromIntError),
    ForegroundType(ServiceTypeError),
    Projection(jni::errors::Error),
    NoProjection,
    Record(jni::errors::Error),
}

impl Display for CaptureError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::NoApplication => "the application context is missing",
            Self::Encoding(_) => "the playback capture cannot deliver the encoding of the format",
            Self::SampleRate(_) => "the capture rate does not fit a Java int",
            Self::Channel(_) => "the playback capture cannot record a channel of the format",
            Self::ReadSize(_) => "a packet of the capture format does not fit a Java read",
            Self::ForegroundType(_) => "cannot add the media projection type to the service",
            Self::Projection(_) => "cannot get the media projection",
            Self::NoProjection => "the consent does not include a media projection",
            Self::Record(_) => "cannot make the playback capture",
        })
    }
}

impl StdError for CaptureError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::ForegroundType(error) => Some(error),
            Self::Projection(error) | Self::Record(error) => Some(error),
            Self::SampleRate(error) | Self::ReadSize(error) => Some(error),
            Self::NoApplication | Self::Encoding(_) | Self::Channel(_) | Self::NoProjection => None,
        }
    }
}

#[derive(Debug)]
pub enum CaptureStartError<E> {
    Read(ReadStartError),
    Volume(VolumeError<E>),
}

impl<E> Display for CaptureStartError<E> {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Read(_) => "cannot start reading the playback capture",
            Self::Volume(_) => "cannot silence the media volume",
        })
    }
}

impl<E: StdError + 'static> StdError for CaptureStartError<E> {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Read(error) => Some(error),
            Self::Volume(error) => Some(error),
        }
    }
}
