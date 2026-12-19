// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

mod converter;
mod decode;
mod dither;
mod encode;
mod error;
mod kernel;
mod mix;
mod resample;
#[cfg(test)]
mod test_signals;

pub use converter::{Converter, VehicleFormatConverter};
pub use decode::decode_scaled;
pub use encode::{Encoder, Quantize, encode_float};
pub use error::ResamplerUnaddressable;
