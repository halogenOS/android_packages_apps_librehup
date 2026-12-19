// SPDX-License-Identifier: GPL-3.0-only
use std::num::TryFromIntError;

use jni::objects::JObject;
use jni::refs::Reference;
use jni::{Env, bind_java_type};
use librehup_aosp_host::load_app_class;
use librehup_hosted_audio::{
    ChannelPosition, MAX_CHANNELS, Malformed, SAMPLE_RATES, SampleEncoding, SentFormat,
    VehicleFormat,
};

use crate::aosp::codes;

bind_java_type! {
    pub(crate) AudioFormatParcel => org.halogenos.librehup.projected.contract.AudioFormatParcel,
    hooks {
        load_class = |env, _loader_context, _initialize| {
            load_app_class(env, &AudioFormatParcel::class_name())
        },
    },
    constructors {
        fn new(),
    },
    fields {
        sample_rate: jint,
        encoding: jbyte,
        channel_mask: jint,
    },
}

bind_java_type! {
    pub(crate) AudioCapabilitiesParcel => org.halogenos.librehup.projected.contract.AudioCapabilitiesParcel,
    type_map = {
        AudioFormatParcel => org.halogenos.librehup.projected.contract.AudioFormatParcel,
    },
    hooks {
        load_class = |env, _loader_context, _initialize| {
            load_app_class(env, &AudioCapabilitiesParcel::class_name())
        },
    },
    constructors {
        fn new(),
    },
    fields {
        encodings: jbyte[],
        min_sample_rate: jint,
        max_sample_rate: jint,
        max_channels: jint,
        channel_positions: jint,
        output: AudioFormatParcel,
    },
}

pub(crate) fn read_format(
    env: &mut Env<'_>,
    format: &JObject<'_>,
) -> jni::errors::Result<SentFormat> {
    let format = env.as_cast::<AudioFormatParcel>(format)?;
    Ok(SentFormat {
        sample_rate: u32::try_from(format.sample_rate(env)?).map_err(|_| Malformed),
        encoding: codes::encoding(format.encoding(env)?),
        channels: codes::channels(format.channel_mask(env)?),
    })
}

#[derive(Clone, Copy, Debug)]
struct FormatCodes {
    sample_rate: i32,
    encoding: i8,
    channel_mask: i32,
}

impl TryFrom<VehicleFormat> for FormatCodes {
    type Error = TryFromIntError;

    fn try_from(format: VehicleFormat) -> Result<Self, Self::Error> {
        Ok(Self {
            sample_rate: i32::try_from(format.pcm().sample_rate())?,
            encoding: codes::vehicle_encoding_code(format.encoding()),
            channel_mask: codes::channel_mask(format.pcm().channels().positions()),
        })
    }
}

#[derive(Debug)]
pub(crate) struct CapabilityCodes {
    encodings: Vec<i8>,
    min_sample_rate: i32,
    max_sample_rate: i32,
    max_channels: i32,
    channel_positions: i32,
    output: FormatCodes,
}

impl CapabilityCodes {
    pub(crate) fn new(output: VehicleFormat) -> Result<Self, TryFromIntError> {
        Ok(Self {
            encodings: SampleEncoding::ALL
                .into_iter()
                .filter_map(codes::encoding_code)
                .collect(),
            min_sample_rate: i32::try_from(*SAMPLE_RATES.start())?,
            max_sample_rate: i32::try_from(*SAMPLE_RATES.end())?,
            max_channels: i32::try_from(MAX_CHANNELS)?,
            channel_positions: codes::channel_mask(ChannelPosition::ALL),
            output: FormatCodes::try_from(output)?,
        })
    }

    pub(crate) fn to_parcel<'local>(
        &self,
        env: &mut Env<'local>,
    ) -> jni::errors::Result<AudioCapabilitiesParcel<'local>> {
        let output = AudioFormatParcel::new(env)?;
        output.set_sample_rate(env, self.output.sample_rate)?;
        output.set_encoding(env, self.output.encoding)?;
        output.set_channel_mask(env, self.output.channel_mask)?;
        let encodings = env.new_byte_array(self.encodings.len())?;
        encodings.set_region(env, 0, &self.encodings)?;
        let capabilities = AudioCapabilitiesParcel::new(env)?;
        capabilities.set_encodings(env, &encodings)?;
        capabilities.set_min_sample_rate(env, self.min_sample_rate)?;
        capabilities.set_max_sample_rate(env, self.max_sample_rate)?;
        capabilities.set_max_channels(env, self.max_channels)?;
        capabilities.set_channel_positions(env, self.channel_positions)?;
        capabilities.set_output(env, &output)?;
        Ok(capabilities)
    }
}
