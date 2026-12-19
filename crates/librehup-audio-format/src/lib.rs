// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

mod frames;
mod gain;
mod layout;
mod pcm;
mod vehicle;

pub use frames::{duration_of, frames_in};
pub use gain::{Gain, GainOutOfRange};
pub use layout::{ChannelLayout, ChannelPosition};
pub use pcm::{FormatRefusal, MAX_CHANNELS, PcmFormat, SAMPLE_RATES, SampleEncoding};
pub use vehicle::{VehicleChannels, VehicleEncoding, VehicleFormat};
