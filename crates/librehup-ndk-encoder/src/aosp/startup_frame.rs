// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::num::{NonZeroU32, TryFromIntError};
use std::time::Duration;

use jni::objects::{IntoAuto, JByteArray, JObject, JObjectArray};
use jni::strings::JNIStr;
use jni::{JValue, jni_sig, jni_str};
use librehup_aap_media::VideoCommand;
use librehup_aosp_host::{call_java, catch_java_exception, java_vm, load_app_class};

use super::settings::{level_value, priority, protocol_mime_type, required_profile};
use super::{ChosenEncoder, EncoderOutput};
use crate::codec_configuration::{FrameBeforeCodecConfiguration, SentCodecConfiguration};
use crate::validated::ValidatedSettings;
use crate::{EncoderSettings, SettingsError, StartupFrameRect};

const STARTUP_FRAME_ENCODER_CLASS: &JNIStr = jni_str!("org.halogenos.librehup.StartupFrameEncoder");

struct ValidatedRect {
    left: i32,
    top: i32,
    width: i32,
    height: i32,
    dpi: i32,
}

impl ValidatedRect {
    fn new(rect: StartupFrameRect, dpi: NonZeroU32) -> Result<Self, TryFromIntError> {
        Ok(Self {
            left: i32::try_from(rect.left)?,
            top: i32::try_from(rect.top)?,
            width: i32::try_from(rect.width)?,
            height: i32::try_from(rect.height)?,
            dpi: i32::try_from(dpi.get())?,
        })
    }
}

/// # Errors
/// Returns settings validation, JNI, or encoder output errors if the startup frame cannot be
/// generated.
pub fn encode_startup_frame(
    chosen: &ChosenEncoder,
    settings: &EncoderSettings,
    shown: StartupFrameRect,
    dpi: NonZeroU32,
    label: &str,
    timestamp: Duration,
) -> Result<Vec<EncoderOutput>, StartupFrameError> {
    let validated = ValidatedSettings::try_from(settings)
        .map_err(StartupFrameError::InvalidSettings)?
        .with_max_operating_rate(chosen.max_supported_fps());
    let rect = ValidatedRect::new(shown, dpi).map_err(StartupFrameError::InvalidRect)?;
    let vm = java_vm().ok_or(StartupFrameError::HostUnavailable)?;
    let (csd, key_frame) = call_java(vm, |env| {
        encode_on_jvm(env, chosen, validated, &rect, label)
            .map_err(|error| catch_java_exception(env, error))
    })
    .map_err(StartupFrameError::Jni)?
    .ok_or(StartupFrameError::NoOutput)?;

    let mut sent_configuration = SentCodecConfiguration::new(validated.codec());
    let mut outputs = Vec::new();
    if !csd.is_empty() {
        admit(
            &mut sent_configuration,
            VideoCommand::CodecConfiguration { bytes: csd },
            false,
            &mut outputs,
        )?;
    }
    admit(
        &mut sent_configuration,
        VideoCommand::Frame {
            timestamp,
            bytes: key_frame,
        },
        true,
        &mut outputs,
    )?;
    Ok(outputs)
}

fn admit(
    sent_configuration: &mut SentCodecConfiguration,
    command: VideoCommand,
    key_frame: bool,
    outputs: &mut Vec<EncoderOutput>,
) -> Result<(), StartupFrameError> {
    let admitted =
        sent_configuration
            .admit(command, key_frame)
            .map_err(|FrameBeforeCodecConfiguration| {
                StartupFrameError::FrameBeforeCodecConfiguration
            })?;
    for command in admitted {
        let is_frame = matches!(command, VideoCommand::Frame { .. });
        outputs.push(EncoderOutput {
            command,
            key_frame: is_frame && key_frame,
        });
    }
    Ok(())
}

fn encode_on_jvm(
    env: &mut jni::Env<'_>,
    chosen: &ChosenEncoder,
    settings: ValidatedSettings,
    rect: &ValidatedRect,
    label: &str,
) -> jni::errors::Result<Option<(Vec<u8>, Vec<u8>)>> {
    let class = load_app_class(env, STARTUP_FRAME_ENCODER_CLASS)?.auto();
    let codec_name = match chosen {
        ChosenEncoder::Hardware { name, .. } => JObject::from(env.new_string(name.as_str())?),
        ChosenEncoder::PickedBySystem => JObject::null(),
    }
    .auto();
    let mime = JObject::from(env.new_string(protocol_mime_type(settings.codec()))?).auto();
    let operating_rate = match settings.operating_rate {
        Some(rate) => env
            .call_static_method(
                jni_str!("java/lang/Integer"),
                jni_str!("valueOf"),
                jni_sig!("(I)Ljava/lang/Integer;"),
                &[JValue::Int(rate)],
            )?
            .l()?,
        None => JObject::null(),
    }
    .auto();
    let label = JObject::from(env.new_string(label)?).auto();
    let result = env
        .call_static_method(
            &class,
            jni_str!("encode"),
            jni_sig!(
                "(Ljava/lang/String;Ljava/lang/String;IIIIIIIIIILjava/lang/Integer;ZIIIIILjava/lang/String;)[[B"
            ),
            &[
                JValue::Object(&codec_name),
                JValue::Object(&mime),
                JValue::Int(settings.width),
                JValue::Int(settings.height),
                JValue::Int(settings.bit_rate),
                JValue::Int(settings.frame_rate),
                JValue::Int(settings.i_frame_interval),
                JValue::Int(required_profile(settings.codec())),
                JValue::Int(level_value(settings.level)),
                JValue::Int(settings.max_b_frames),
                JValue::Int(priority(settings.priority)),
                JValue::Int(settings.latency),
                JValue::Object(&operating_rate),
                JValue::Bool(true),
                JValue::Int(rect.left),
                JValue::Int(rect.top),
                JValue::Int(rect.width),
                JValue::Int(rect.height),
                JValue::Int(rect.dpi),
                JValue::Object(&label),
            ],
        )?
        .l()?;
    if result.is_null() {
        return Ok(None);
    }
    // SAFETY: StartupFrameEncoder.encode returns byte[][] (`[[B`), and into_raw transfers the
    // live local array reference without creating another owner.
    let buffers = unsafe { JObjectArray::<JByteArray>::from_raw(env, result.into_raw()) }.auto();
    if buffers.len(env)? < 2 {
        return Ok(None);
    }
    let csd_array = buffers.get_element(env, 0)?.auto();
    let csd = env.convert_byte_array(csd_array)?;
    let frame_array = buffers.get_element(env, 1)?.auto();
    let frame = env.convert_byte_array(frame_array)?;
    if frame.is_empty() {
        return Ok(None);
    }
    Ok(Some((csd, frame)))
}

#[derive(Debug)]
pub enum StartupFrameError {
    InvalidSettings(SettingsError),
    InvalidRect(TryFromIntError),
    HostUnavailable,
    Jni(jni::errors::Error),
    NoOutput,
    FrameBeforeCodecConfiguration,
}

impl Display for StartupFrameError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidSettings(_) => {
                formatter.write_str("cannot validate encoder settings for startup frame")
            }
            Self::InvalidRect(_) => {
                formatter.write_str("the shown viewport rectangle exceeds the JVM integer field")
            }
            Self::HostUnavailable => formatter.write_str("the Java VM is unavailable"),
            Self::Jni(_) => formatter.write_str("the startup frame encoder call failed"),
            Self::NoOutput => {
                formatter.write_str("the startup frame encoder produced no encoded frame")
            }
            Self::FrameBeforeCodecConfiguration => formatter.write_str(
                "the startup frame encoder produced a frame before its codec configuration",
            ),
        }
    }
}

impl StdError for StartupFrameError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::InvalidSettings(error) => Some(error),
            Self::InvalidRect(error) => Some(error),
            Self::Jni(error) => Some(error),
            Self::HostUnavailable | Self::NoOutput | Self::FrameBeforeCodecConfiguration => None,
        }
    }
}
