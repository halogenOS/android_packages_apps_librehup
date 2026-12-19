// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

mod capture;
mod channel;
mod convert;
mod effect;
mod fault;
mod format;
mod pacer;
mod pending;
mod reader;
mod record;
mod ring;
mod rings;
mod size;
mod source;
mod stream;
#[cfg(any(test, feature = "test-support"))]
pub mod test_support;
mod vehicle;

pub use capture::{
    Capture, CaptureActivity, CaptureEnded, CaptureRefusal, CaptureWriter, CapturedAudioDropped,
};
pub use channel::VehicleAudioChannel;
pub use effect::{
    AudioCall, DeviceOutputId, Effect, FormatNotPlayable, MixLayer, NotPlayableOnVehicle, Opened,
    Refusal, Source, StreamCall, StreamId, VehicleAudioCommand, VehicleAudioEvent,
};
pub use fault::{Away, ContractBreach, StreamFailure, StreamFault};
pub use format::{SentFormat, SentFormatRefusal};
pub use librehup_audio_convert::Converter;
pub use librehup_audio_format::{
    ChannelLayout, ChannelPosition, FormatRefusal, Gain, GainOutOfRange, MAX_CHANNELS, PcmFormat,
    SAMPLE_RATES, SampleEncoding, VehicleChannels, VehicleEncoding, VehicleFormat, duration_of,
    frames_in,
};
pub use librehup_audio_output_format::VehicleFormats;
pub use record::HostedAudio;
pub use ring::{Count, Malformed, OutsideRing, Played, Position, StreamEnd, StreamRing};
pub use size::{PageSize, RingMemory, RingSize};
pub use vehicle::VehicleFocus;
