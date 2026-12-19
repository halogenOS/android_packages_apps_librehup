// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::marker::PhantomData;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use librehup_aap_media::{VideoCodec, VideoCommand};
use librehup_cause_chain::CauseChain;
use ndk::media::media_codec::{AsyncNotifyCallback, BufferInfo, MediaCodec, MediaCodecDirection};
use ndk::media::media_format::MediaFormat;
use ndk::media_error::MediaError;
use ndk::native_window::NativeWindow;

use crate::codec_configuration::{FrameBeforeCodecConfiguration, SentCodecConfiguration};
use crate::output::{BufferFlagMasks, BufferMetadata};
use crate::validated::ValidatedSettings;
use crate::{EncodedBuffer, EncoderSettings, OutputBufferError, OutputError, SettingsError};

mod discovery;
mod settings;
mod startup_frame;

pub use discovery::{ChosenEncoder, CodecDiscoveryError, EncoderName};
use settings::{protocol_mime_type, request_sync_frame};
pub use startup_frame::{StartupFrameError, encode_startup_frame};

/// # Errors
/// Returns invalid settings, an unavailable host or a codec-query failure.
pub fn choose_encoders(
    wanted: &[EncoderSettings],
) -> Result<Vec<Option<ChosenEncoder>>, CodecDiscoveryError> {
    discovery::choose(wanted)
}

pub struct Encoder {
    codec: MediaCodec,
    sent_configuration: SentCodecConfiguration,
    thread_bound: PhantomData<*const ()>,
}

pub struct EncoderEvent(CodecEvent);

pub struct StartedEncoder {
    pub encoder: Encoder,
    pub input: InputSurface,
    pub refused: Vec<RefusedKey>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OptionalKey {
    OperatingRate,
    SyncFrameHeaders,
}

impl OptionalKey {
    const IN_DROP_ORDER: [Self; 2] = [Self::OperatingRate, Self::SyncFrameHeaders];
    const WITHOUT_OPERATING_RATE: [Self; 1] = [Self::SyncFrameHeaders];
}

#[derive(Debug)]
pub struct RefusedKey {
    pub key: OptionalKey,
    pub error: EncoderError,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EncoderOutput {
    pub command: VideoCommand,
    pub key_frame: bool,
}

enum CodecEvent {
    Output {
        index: usize,
        metadata: BufferMetadata,
    },
    FormatChanged,
    Error(MediaError),
}

impl Encoder {
    /// # Errors
    /// Returns invalid settings or encoder-startup failures.
    pub fn start(
        chosen: &ChosenEncoder,
        settings: &EncoderSettings,
        events: impl Fn(EncoderEvent) + Send + Sync + 'static,
    ) -> Result<StartedEncoder, EncoderError> {
        let validated = ValidatedSettings::try_from(settings)
            .map_err(EncoderError::InvalidSettings)?
            .with_max_operating_rate(chosen.max_supported_fps());
        let events: Arc<dyn Fn(EncoderEvent) + Send + Sync> = Arc::new(events);
        let mut requested = if validated.operating_rate.is_some() {
            OptionalKey::IN_DROP_ORDER.as_slice()
        } else {
            OptionalKey::WITHOUT_OPERATING_RATE.as_slice()
        };
        let mut refused = Vec::new();
        loop {
            let error = match Self::start_requesting(chosen, validated, requested, &events) {
                Ok((encoder, input)) => {
                    return Ok(StartedEncoder {
                        encoder,
                        input,
                        refused,
                    });
                }
                Err(error) => error,
            };
            match requested.split_first() {
                Some((&key, rest)) if error.refuses_settings() => {
                    refused.push(RefusedKey { key, error });
                    requested = rest;
                }
                _ if refused.is_empty() => return Err(error),
                _ => {
                    return Err(EncoderError::StartWithoutRefusedKeys {
                        refused,
                        error: Box::new(error),
                    });
                }
            }
        }
    }

    fn start_requesting(
        chosen: &ChosenEncoder,
        settings: ValidatedSettings,
        requested: &[OptionalKey],
        events: &Arc<dyn Fn(EncoderEvent) + Send + Sync>,
    ) -> Result<(Self, InputSurface), EncoderError> {
        let mut codec = match chosen {
            ChosenEncoder::Hardware { name, .. } => MediaCodec::from_codec_name(name.as_str())
                .ok_or_else(|| EncoderError::NoEncoder(name.clone()))?,
            ChosenEncoder::PickedBySystem => {
                MediaCodec::from_encoder_type(protocol_mime_type(settings.codec()))
                    .ok_or(EncoderError::NoSystemEncoder(settings.codec()))?
            }
        };
        let active = Arc::new(AtomicBool::new(false));
        register_callbacks(&mut codec, Arc::clone(events), Arc::clone(&active))
            .map_err(EncoderError::SetCallback)?;
        codec
            .configure(
                &settings.format(requested),
                None,
                MediaCodecDirection::Encoder,
            )
            .map_err(EncoderError::Configure)?;
        let surface = codec
            .create_input_surface()
            .map_err(EncoderError::CreateInputSurface)?;
        let disarm = DisarmOnDrop::arm(active);
        codec.start().map_err(EncoderError::Start)?;
        disarm.keep();
        Ok((
            Self {
                codec,
                sent_configuration: SentCodecConfiguration::new(settings.codec()),
                thread_bound: PhantomData,
            },
            InputSurface(surface),
        ))
    }

    /// # Errors
    /// Returns output, codec or malformed-buffer failures, or a frame that comes before any codec
    /// configuration.
    pub fn output(&mut self, event: &EncoderEvent) -> Result<Vec<EncoderOutput>, EncoderError> {
        match event.0 {
            CodecEvent::Output { index, metadata } => self.copy_output(index, metadata),
            CodecEvent::FormatChanged => self
                .format_codec_configuration()
                .map_or_else(|| Ok(Vec::new()), |command| self.admit(command, false)),
            CodecEvent::Error(error) => Err(EncoderError::Codec(error)),
        }
    }

    /// # Errors
    /// Returns the failure to pass the request to the encoder.
    pub fn request_key_frame(&self) -> Result<(), EncoderError> {
        let mut parameters = MediaFormat::new();
        parameters.set_i32(request_sync_frame(), 0);
        self.codec
            .set_parameters(parameters)
            .map_err(EncoderError::RequestKeyFrame)
    }

    fn copy_output(
        &mut self,
        index: usize,
        metadata: BufferMetadata,
    ) -> Result<Vec<EncoderOutput>, EncoderError> {
        let copied = self.copy_buffer(index, metadata);
        let released = self.codec.release_output_buffer_by_index(index, false);
        match (copied, released) {
            (Ok(buffer), Ok(())) => {
                let key_frame = buffer.flags.is_key_frame();
                buffer
                    .into_output()
                    .map_err(EncoderError::Output)?
                    .map_or_else(|| Ok(Vec::new()), |command| self.admit(command, key_frame))
            }
            (Err(error), Ok(())) => Err(EncoderError::InvalidOutputBuffer(error)),
            (result, Err(error)) => Err(EncoderError::ReleaseOutput {
                error,
                buffer: result.err(),
            }),
        }
    }

    fn copy_buffer(
        &self,
        index: usize,
        metadata: BufferMetadata,
    ) -> Result<EncodedBuffer, OutputBufferError> {
        let available = self
            .codec
            .output_buffer(index)
            .ok_or(OutputBufferError::Unavailable)?;
        EncodedBuffer::from_raw(
            metadata,
            available,
            BufferFlagMasks {
                codec_configuration: ndk_sys::AMEDIACODEC_BUFFER_FLAG_CODEC_CONFIG,
                end_of_stream: ndk_sys::AMEDIACODEC_BUFFER_FLAG_END_OF_STREAM,
                key_frame: ndk_sys::AMEDIACODEC_BUFFER_FLAG_KEY_FRAME,
            },
        )
    }

    fn format_codec_configuration(&self) -> Option<VideoCommand> {
        let format = self.codec.output_format();
        let bytes: Vec<u8> = ["csd-0", "csd-1"]
            .into_iter()
            .filter_map(|key| format.buffer(key))
            .flatten()
            .copied()
            .collect();
        (!bytes.is_empty()).then_some(VideoCommand::CodecConfiguration { bytes })
    }

    fn admit(
        &mut self,
        command: VideoCommand,
        key_frame: bool,
    ) -> Result<Vec<EncoderOutput>, EncoderError> {
        self.sent_configuration
            .admit(command, key_frame)
            .map(|admitted| {
                admitted
                    .into_iter()
                    .map(|command| {
                        let is_frame = matches!(command, VideoCommand::Frame { .. });
                        EncoderOutput {
                            command,
                            key_frame: is_frame && key_frame,
                        }
                    })
                    .collect()
            })
            .map_err(|FrameBeforeCodecConfiguration| EncoderError::FrameBeforeCodecConfiguration)
    }

    /// # Errors
    /// Returns the encoder stop failure and consumes the encoder either way.
    pub fn stop(self) -> Result<(), EncoderError> {
        self.codec.stop().map_err(EncoderError::Stop)
    }
}

struct DisarmOnDrop(Option<Arc<AtomicBool>>);

impl DisarmOnDrop {
    fn arm(active: Arc<AtomicBool>) -> Self {
        active.store(true, Ordering::Release);
        Self(Some(active))
    }

    fn keep(mut self) {
        self.0 = None;
    }
}

impl Drop for DisarmOnDrop {
    fn drop(&mut self) {
        if let Some(active) = self.0.take() {
            active.store(false, Ordering::Release);
        }
    }
}

fn register_callbacks(
    codec: &mut MediaCodec,
    events: Arc<dyn Fn(EncoderEvent) + Send + Sync>,
    active: Arc<AtomicBool>,
) -> Result<(), MediaError> {
    let emit: Arc<dyn Fn(EncoderEvent) + Send + Sync> = Arc::new(move |event| {
        if active.load(Ordering::Acquire) {
            events(event);
        }
    });
    let output_events = Arc::clone(&emit);
    let format_events = Arc::clone(&emit);
    codec.set_async_notify_callback(Some(AsyncNotifyCallback {
        on_input_available: None,
        on_output_available: Some(Box::new(move |index, info| {
            output_events(EncoderEvent(CodecEvent::Output {
                index,
                metadata: buffer_metadata(info),
            }));
        })),
        on_format_changed: Some(Box::new(move |_format| {
            format_events(EncoderEvent(CodecEvent::FormatChanged));
        })),
        on_error: Some(Box::new(move |error, _action_code, _detail| {
            emit(EncoderEvent(CodecEvent::Error(error)));
        })),
    }))
}

fn buffer_metadata(info: &BufferInfo) -> BufferMetadata {
    BufferMetadata {
        offset: info.offset(),
        size: info.size(),
        presentation_time_us: info.presentation_time_us(),
        flags: info.flags(),
    }
}

#[derive(Debug)]
pub struct InputSurface(NativeWindow);

impl InputSurface {
    #[must_use]
    pub fn into_native_window(self) -> NativeWindow {
        self.0
    }
}

impl Display for RefusedKey {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self.key {
            OptionalKey::OperatingRate => {
                "the video encoder refused the operating rate and encodes at the frame rate"
            }
            OptionalKey::SyncFrameHeaders => {
                "the video encoder refused to put the codec configuration in front of each key \
                 frame and sends it once"
            }
        })
    }
}

impl StdError for RefusedKey {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        Some(&self.error)
    }
}

#[derive(Debug)]
pub enum EncoderError {
    InvalidSettings(SettingsError),
    NoEncoder(EncoderName),
    NoSystemEncoder(VideoCodec),
    SetCallback(MediaError),
    Configure(MediaError),
    CreateInputSurface(MediaError),
    Start(MediaError),
    StartWithoutRefusedKeys {
        refused: Vec<RefusedKey>,
        error: Box<EncoderError>,
    },
    Codec(MediaError),
    RequestKeyFrame(MediaError),
    InvalidOutputBuffer(OutputBufferError),
    ReleaseOutput {
        error: MediaError,
        buffer: Option<OutputBufferError>,
    },
    Output(OutputError),
    FrameBeforeCodecConfiguration,
    Stop(MediaError),
}

impl Display for EncoderError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidSettings(_) => formatter.write_str("cannot validate the encoder settings"),
            Self::NoEncoder(name) => write!(formatter, "cannot create the encoder {name}"),
            Self::NoSystemEncoder(codec) => {
                write!(formatter, "the system picks no encoder for {codec:?}")
            }
            Self::SetCallback(_) => formatter.write_str("cannot register encoder output callbacks"),
            Self::Configure(_) => formatter.write_str("cannot configure the video encoder"),
            Self::CreateInputSurface(_) => {
                formatter.write_str("cannot create the encoder input surface")
            }
            Self::Start(_) => formatter.write_str("cannot start the video encoder"),
            Self::StartWithoutRefusedKeys { refused, .. } => {
                formatter
                    .write_str("cannot start the video encoder without the keys it refused")?;
                refused
                    .iter()
                    .try_for_each(|refused| write!(formatter, " ({})", CauseChain(refused)))
            }
            Self::RequestKeyFrame(_) => {
                formatter.write_str("cannot request a key frame from the video encoder")
            }
            Self::Codec(_) => formatter.write_str("the video encoder failed"),
            Self::InvalidOutputBuffer(_) => {
                formatter.write_str("cannot copy an encoder output buffer")
            }
            Self::ReleaseOutput { buffer: None, .. } => {
                formatter.write_str("cannot release encoder output")
            }
            Self::ReleaseOutput {
                buffer: Some(buffer),
                ..
            } => write!(
                formatter,
                "cannot release encoder output after rejecting an invalid output buffer ({})",
                CauseChain(buffer)
            ),
            Self::Output(_) => {
                formatter.write_str("cannot turn the encoder output into a video command")
            }
            Self::FrameBeforeCodecConfiguration => formatter
                .write_str("the video encoder produced a frame before its codec configuration"),
            Self::Stop(_) => formatter.write_str("cannot stop the video encoder"),
        }
    }
}

impl EncoderError {
    const fn refuses_settings(&self) -> bool {
        matches!(
            self,
            Self::Configure(error) | Self::CreateInputSurface(error) | Self::Start(error)
                if !matches!(
                    error,
                    MediaError::CodecErrorReclaimed | MediaError::CodecErrorInsufficientResource
                )
        )
    }

    #[must_use]
    pub fn is_reclaimed(&self) -> bool {
        match self {
            Self::Codec(error)
            | Self::RequestKeyFrame(error)
            | Self::ReleaseOutput { error, .. }
            | Self::Stop(error)
            | Self::Start(error)
            | Self::Configure(error)
            | Self::CreateInputSurface(error) => matches!(error, MediaError::CodecErrorReclaimed),
            Self::StartWithoutRefusedKeys { error, .. } => error.is_reclaimed(),
            Self::InvalidSettings(_)
            | Self::NoEncoder(_)
            | Self::NoSystemEncoder(_)
            | Self::SetCallback(_)
            | Self::InvalidOutputBuffer(_)
            | Self::Output(_)
            | Self::FrameBeforeCodecConfiguration => false,
        }
    }

    #[must_use]
    pub fn is_recoverable_start_failure(&self) -> bool {
        match self {
            Self::Configure(error) | Self::CreateInputSurface(error) | Self::Start(error) => {
                matches!(
                    error,
                    MediaError::CodecErrorReclaimed
                        | MediaError::CodecErrorInsufficientResource
                        | MediaError::ErrorUnknown
                )
            }
            Self::StartWithoutRefusedKeys { error, .. } => error.is_recoverable_start_failure(),
            Self::InvalidSettings(_)
            | Self::NoEncoder(_)
            | Self::NoSystemEncoder(_)
            | Self::SetCallback(_)
            | Self::Codec(_)
            | Self::RequestKeyFrame(_)
            | Self::InvalidOutputBuffer(_)
            | Self::ReleaseOutput { .. }
            | Self::Output(_)
            | Self::FrameBeforeCodecConfiguration
            | Self::Stop(_) => false,
        }
    }
}

impl StdError for EncoderError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::InvalidSettings(error) => Some(error),
            Self::SetCallback(error)
            | Self::Configure(error)
            | Self::CreateInputSurface(error)
            | Self::Start(error)
            | Self::Codec(error)
            | Self::Stop(error)
            | Self::RequestKeyFrame(error)
            | Self::ReleaseOutput { error, .. } => Some(error),
            Self::InvalidOutputBuffer(error) => Some(error),
            Self::Output(error) => Some(error),
            Self::StartWithoutRefusedKeys { error, .. } => Some(error.as_ref()),
            Self::NoEncoder(_) | Self::NoSystemEncoder(_) | Self::FrameBeforeCodecConfiguration => {
                None
            }
        }
    }
}
