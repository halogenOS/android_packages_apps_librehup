// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};

use jni::objects::{Auto, IntoAuto, JIntArray, JObject, JObjectArray, JString};
use jni::{JValue, jni_sig, jni_str};
use librehup_aap_media::VideoCodec;
use librehup_aosp_host::{call_java, catch_java_exception, java_vm, log_warning};

use super::settings::{EncoderNeeds, protocol_mime_type, regular_codecs, surface_color_format};
use crate::validated::{ValidatedSettings, floor_supported_fps};
use crate::{EncoderSettings, SettingsError};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ChosenEncoder {
    Hardware {
        name: EncoderName,
        max_supported_fps: Option<i32>,
    },
    PickedBySystem,
}

impl ChosenEncoder {
    pub(super) const fn max_supported_fps(&self) -> Option<i32> {
        match self {
            Self::Hardware {
                max_supported_fps, ..
            } => *max_supported_fps,
            Self::PickedBySystem => None,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EncoderName(String);

impl EncoderName {
    pub(super) fn as_str(&self) -> &str {
        &self.0
    }
}

impl Display for EncoderName {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

const fn system_may_encode(codec: VideoCodec) -> bool {
    matches!(codec, VideoCodec::H264Baseline)
}

struct HardwareEncoder {
    name: EncoderName,
    max_supported_fps: Option<i32>,
}

pub(super) fn choose(
    wanted: &[EncoderSettings],
) -> Result<Vec<Option<ChosenEncoder>>, CodecDiscoveryError> {
    let needs: Vec<EncoderNeeds> = (wanted.iter())
        .map(|settings| ValidatedSettings::try_from(settings).map(|valid| valid.needs()))
        .collect::<Result<_, _>>()
        .map_err(CodecDiscoveryError::InvalidSettings)?;
    let vm = java_vm().ok_or(CodecDiscoveryError::HostUnavailable)?;
    let hardware = call_java(vm, |env| hardware_encoders_for(env, &needs))
        .map_err(CodecDiscoveryError::Query)?;
    Ok((needs.iter().zip(hardware))
        .map(|(needs, hardware)| {
            hardware
                .map(
                    |HardwareEncoder {
                         name,
                         max_supported_fps,
                     }| ChosenEncoder::Hardware {
                        name,
                        max_supported_fps,
                    },
                )
                .or_else(|| system_may_encode(needs.codec).then_some(ChosenEncoder::PickedBySystem))
        })
        .collect())
}

fn hardware_encoders_for(
    env: &mut jni::Env<'_>,
    needs: &[EncoderNeeds],
) -> jni::errors::Result<Vec<Option<HardwareEncoder>>> {
    let infos = codec_infos(env)?.auto();
    let mut chosen: Vec<Option<HardwareEncoder>> = Vec::with_capacity(needs.len());
    chosen.resize_with(needs.len(), || None);
    for index in 0..infos.len(env)? {
        let info = infos.get_element(env, index)?.auto();
        if !is_hardware_encoder(env, &info)? {
            continue;
        }
        for codec in VideoCodec::ALL {
            let Some(capabilities) = surface_capabilities(env, &info, codec)? else {
                continue;
            };
            let profile_levels = profile_levels(env, &capabilities)?;
            let video = env
                .call_method(
                    &capabilities,
                    jni_str!("getVideoCapabilities"),
                    jni_sig!("()Landroid/media/MediaCodecInfo$VideoCapabilities;"),
                    &[],
                )?
                .l()?
                .auto();
            if video.is_null() {
                continue;
            }
            for (slot, needs) in chosen.iter_mut().zip(needs) {
                if slot.is_none()
                    && needs.codec == codec
                    && covers(&profile_levels, needs)
                    && supports_size_and_rate(env, &video, needs)?
                {
                    let name = name_of(env, &info)?;
                    let max_supported_fps = supported_max_fps(env, &video, needs);
                    *slot = Some(HardwareEncoder {
                        name,
                        max_supported_fps,
                    });
                }
            }
        }
    }
    Ok(chosen)
}

fn covers(profile_levels: &[(i32, i32)], needs: &EncoderNeeds) -> bool {
    (profile_levels.iter())
        .any(|&(profile, level)| profile == needs.profile && level >= needs.level)
}

fn codec_infos<'local>(
    env: &mut jni::Env<'local>,
) -> jni::errors::Result<JObjectArray<'local, JObject<'local>>> {
    let list = env
        .new_object(
            jni_str!("android/media/MediaCodecList"),
            jni_sig!("(I)V"),
            &[JValue::Int(regular_codecs())],
        )?
        .auto();
    let infos = env
        .call_method(
            &list,
            jni_str!("getCodecInfos"),
            jni_sig!("()[Landroid/media/MediaCodecInfo;"),
            &[],
        )?
        .l()?;
    // SAFETY: MediaCodecList.getCodecInfos returns MediaCodecInfo[], and into_raw transfers
    // the live local array reference without creating another owner.
    Ok(unsafe { JObjectArray::<JObject>::from_raw(env, infos.into_raw()) })
}

fn is_hardware_encoder(env: &mut jni::Env<'_>, info: &JObject<'_>) -> jni::errors::Result<bool> {
    Ok(env
        .call_method(info, jni_str!("isEncoder"), jni_sig!("()Z"), &[])?
        .z()?
        && env
            .call_method(
                info,
                jni_str!("isHardwareAccelerated"),
                jni_sig!("()Z"),
                &[],
            )?
            .z()?)
}

fn surface_capabilities<'local>(
    env: &mut jni::Env<'local>,
    info: &JObject<'_>,
    codec: VideoCodec,
) -> jni::errors::Result<Option<Auto<'local, JObject<'local>>>> {
    if !supports_type(env, info, codec)? {
        return Ok(None);
    }
    let mime = JObject::from(env.new_string(protocol_mime_type(codec))?).auto();
    let capabilities = env
        .call_method(
            info,
            jni_str!("getCapabilitiesForType"),
            jni_sig!("(Ljava/lang/String;)Landroid/media/MediaCodecInfo$CodecCapabilities;"),
            &[JValue::Object(&mime)],
        )?
        .l()?
        .auto();
    Ok(supports_surface(env, &capabilities)?.then_some(capabilities))
}

fn supports_type(
    env: &mut jni::Env<'_>,
    info: &JObject<'_>,
    codec: VideoCodec,
) -> jni::errors::Result<bool> {
    let types = env
        .call_method(
            info,
            jni_str!("getSupportedTypes"),
            jni_sig!("()[Ljava/lang/String;"),
            &[],
        )?
        .l()?;
    // SAFETY: MediaCodecInfo.getSupportedTypes returns String[], and into_raw transfers the live
    // local array reference without creating another owner.
    let types = unsafe { JObjectArray::<JString>::from_raw(env, types.into_raw()) }.auto();
    for index in 0..types.len(env)? {
        let name = types.get_element(env, index)?.auto();
        if name.mutf8_chars(env)?.to_str() == protocol_mime_type(codec) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn supports_surface(
    env: &mut jni::Env<'_>,
    capabilities: &JObject<'_>,
) -> jni::errors::Result<bool> {
    let formats = env
        .get_field(capabilities, jni_str!("colorFormats"), jni_sig!("[I"))?
        .l()?;
    // SAFETY: CodecCapabilities.colorFormats is an int[], and into_raw transfers the live local
    // array reference without creating another owner.
    let formats = unsafe { JIntArray::from_raw(env, formats.into_raw()) }.auto();
    let mut values = vec![0; formats.len(env)?];
    formats.get_region(env, 0, &mut values)?;
    Ok(values.contains(&surface_color_format()))
}

fn profile_levels(
    env: &mut jni::Env<'_>,
    capabilities: &JObject<'_>,
) -> jni::errors::Result<Vec<(i32, i32)>> {
    let levels = env
        .get_field(
            capabilities,
            jni_str!("profileLevels"),
            jni_sig!("[Landroid/media/MediaCodecInfo$CodecProfileLevel;"),
        )?
        .l()?;
    // SAFETY: CodecCapabilities.profileLevels is a CodecProfileLevel[], and into_raw transfers
    // the live local array reference without creating another owner.
    let levels = unsafe { JObjectArray::<JObject>::from_raw(env, levels.into_raw()) }.auto();
    (0..levels.len(env)?)
        .map(|index| {
            let entry = levels.get_element(env, index)?.auto();
            let profile = env
                .get_field(&entry, jni_str!("profile"), jni_sig!("I"))?
                .i()?;
            let level = env
                .get_field(&entry, jni_str!("level"), jni_sig!("I"))?
                .i()?;
            Ok((profile, level))
        })
        .collect()
}

fn supports_size_and_rate(
    env: &mut jni::Env<'_>,
    video: &JObject<'_>,
    needs: &EncoderNeeds,
) -> jni::errors::Result<bool> {
    env.call_method(
        video,
        jni_str!("areSizeAndRateSupported"),
        jni_sig!("(IID)Z"),
        &[
            JValue::Int(needs.width),
            JValue::Int(needs.height),
            JValue::Double(f64::from(needs.frame_rate)),
        ],
    )?
    .z()
}

fn supported_max_fps(
    env: &mut jni::Env<'_>,
    video: &JObject<'_>,
    needs: &EncoderNeeds,
) -> Option<i32> {
    match query_supported_max_fps(env, video, needs) {
        Ok(max_fps) => max_fps,
        Err(error) => {
            let error = catch_java_exception(env, error);
            if env.exception_check() {
                env.exception_clear();
            }
            log_warning("cannot read codec supported frame rate upper bound", &error);
            None
        }
    }
}

fn query_supported_max_fps(
    env: &mut jni::Env<'_>,
    video: &JObject<'_>,
    needs: &EncoderNeeds,
) -> jni::errors::Result<Option<i32>> {
    let range = env
        .call_method(
            video,
            jni_str!("getSupportedFrameRatesFor"),
            jni_sig!("(II)Landroid/util/Range;"),
            &[JValue::Int(needs.width), JValue::Int(needs.height)],
        )?
        .l()?
        .auto();
    if range.is_null() {
        return Ok(None);
    }
    let upper = env
        .call_method(
            &range,
            jni_str!("getUpper"),
            jni_sig!("()Ljava/lang/Comparable;"),
            &[],
        )?
        .l()?
        .auto();
    if upper.is_null() {
        return Ok(None);
    }
    let upper_fps = env
        .call_method(&upper, jni_str!("doubleValue"), jni_sig!("()D"), &[])?
        .d()?;
    Ok(floor_supported_fps(upper_fps))
}

fn name_of(env: &mut jni::Env<'_>, info: &JObject<'_>) -> jni::errors::Result<EncoderName> {
    let name = env
        .call_method(
            info,
            jni_str!("getName"),
            jni_sig!("()Ljava/lang/String;"),
            &[],
        )?
        .l()?;
    // SAFETY: MediaCodecInfo.getName returns String, and into_raw transfers the live local
    // reference without creating another owner.
    let name = unsafe { JString::from_raw(env, name.into_raw()) }.auto();
    Ok(EncoderName(name.mutf8_chars(env)?.to_str().into_owned()))
}

#[derive(Debug)]
pub enum CodecDiscoveryError {
    InvalidSettings(SettingsError),
    HostUnavailable,
    Query(jni::errors::Error),
}

impl Display for CodecDiscoveryError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidSettings(_) => {
                formatter.write_str("cannot validate the settings to find a video encoder for")
            }
            Self::HostUnavailable => formatter.write_str("the Java VM is unavailable"),
            Self::Query(_) => formatter.write_str("cannot query video encoder capabilities"),
        }
    }
}

impl StdError for CodecDiscoveryError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::InvalidSettings(error) => Some(error),
            Self::Query(error) => Some(error),
            Self::HostUnavailable => None,
        }
    }
}
