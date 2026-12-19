// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;

use librehup_audio_format::{Gain, PcmFormat, VehicleFormat};

use crate::ResamplerUnaddressable;
use crate::decode::decode_scaled;
use crate::encode::Quantize;
use crate::mix::Mix;
use crate::resample::Resampling;

#[cfg(test)]
mod tests;

pub trait Converter: Sized {
    type Error: StdError + 'static;

    /// # Errors
    /// Returns an error when the converter cannot convert `from` into `to`.
    fn new(from: PcmFormat, to: VehicleFormat) -> Result<Self, Self::Error>;

    fn convert(&mut self, input: &[u8], gain: Gain, output: &mut Vec<f64>);

    fn finish(&mut self, output: &mut Vec<f64>);

    fn quantize(&self) -> Quantize;
}

#[derive(Debug)]
pub struct VehicleFormatConverter {
    from: PcmFormat,
    mix: Mix,
    resampling: Resampling,
    quantize: Quantize,
    decoded: Vec<f64>,
    mixed: Vec<f64>,
}

impl Converter for VehicleFormatConverter {
    type Error = ResamplerUnaddressable;

    fn new(from: PcmFormat, to: VehicleFormat) -> Result<Self, Self::Error> {
        let mix = Mix::new(from.channels(), to.channels());
        let (from_rate, to_rate) = (from.sample_rate(), to.sample_rate());
        let resampling = Resampling::new(from_rate, to_rate, mix.channels()).map_err(|cause| {
            ResamplerUnaddressable {
                from: from_rate,
                to: to_rate,
                cause,
            }
        })?;
        let keeps_steps = resampling.keeps_samples()
            && mix.keeps_samples()
            && from.encoding().converts_exactly_to(to.encoding().into());
        Ok(Self {
            from,
            mix,
            resampling,
            quantize: if keeps_steps {
                Quantize::Exact
            } else {
                Quantize::Dither
            },
            decoded: Vec::new(),
            mixed: Vec::new(),
        })
    }

    fn convert(&mut self, input: &[u8], gain: Gain, output: &mut Vec<f64>) {
        self.decoded.clear();
        self.mixed.clear();
        decode_scaled(self.from, input, gain, &mut self.decoded);
        self.mix.apply(&self.decoded, &mut self.mixed);
        self.resampling.push(&self.mixed, output);
    }

    fn finish(&mut self, output: &mut Vec<f64>) {
        self.resampling.finish(output);
    }

    fn quantize(&self) -> Quantize {
        self.quantize
    }
}
