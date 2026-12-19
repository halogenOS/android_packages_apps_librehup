// SPDX-License-Identifier: GPL-3.0-only
use librehup_audio_convert::{Encoder, Quantize, decode_scaled};
use librehup_audio_format::{Gain, VehicleFormat};

use crate::compressor::Compressor;
use crate::duck::Duck;
use crate::limiter::Limiter;
use crate::settle::Settled;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Bus {
    Foreground,
    Background,
}

#[derive(Clone, Debug, PartialEq)]
pub enum VehicleSamples {
    Untouched(Vec<u8>),
    Float {
        samples: Vec<f64>,
        quantize: Quantize,
    },
}

impl VehicleSamples {
    #[must_use]
    pub const fn quantize(&self) -> Quantize {
        match self {
            Self::Untouched(_) => Quantize::Exact,
            Self::Float { quantize, .. } => *quantize,
        }
    }

    #[must_use]
    pub fn frames(&self, format: VehicleFormat) -> usize {
        let samples = match self {
            Self::Untouched(bytes) => bytes.len() / usize::from(format.encoding().bytes()),
            Self::Float { samples, .. } => samples.len(),
        };
        samples / format.channels().samples_per_frame()
    }
}

#[derive(Debug)]
pub struct Mixer {
    format: VehicleFormat,
    channels: usize,
    compressor: Compressor,
    limiter: Limiter,
    duck: Duck,
    encoder: Encoder,
    foreground: Vec<f64>,
    background: Vec<f64>,
    decoded: Vec<f64>,
}

impl Mixer {
    #[must_use]
    pub fn new(format: VehicleFormat) -> Self {
        let settled = Settled::of(format.encoding());
        Self {
            format,
            channels: format.channels().samples_per_frame(),
            compressor: Compressor::new(format.sample_rate(), settled),
            limiter: Limiter::new(format.sample_rate(), settled),
            duck: Duck::new(format.sample_rate()),
            encoder: Encoder::new(format.encoding()),
            foreground: Vec::new(),
            background: Vec::new(),
            decoded: Vec::new(),
        }
    }

    #[must_use]
    pub fn at_rest(&self) -> bool {
        self.compressor.at_rest() && self.limiter.at_rest() && self.duck.at_rest()
    }

    #[must_use]
    pub fn mix(&mut self, parts: &[(&VehicleSamples, Bus)], ducked: bool) -> Vec<u8> {
        let compresses = parts.iter().any(|(_, bus)| *bus == Bus::Background);
        if !compresses {
            self.compressor.rest();
        }
        let quantize = match parts {
            [(samples, _)] if !ducked && self.at_rest() => samples.quantize(),
            _ => Quantize::Dither,
        };
        self.foreground.clear();
        self.background.clear();
        for (samples, bus) in parts {
            let sum = match bus {
                Bus::Foreground => &mut self.foreground,
                Bus::Background => &mut self.background,
            };
            match samples {
                VehicleSamples::Untouched(bytes) => {
                    self.decoded.clear();
                    decode_scaled(self.format.pcm(), bytes, Gain::UNITY, &mut self.decoded);
                    add(&self.decoded, sum);
                }
                VehicleSamples::Float { samples, .. } => add(samples, sum),
            }
        }
        let length = self.foreground.len().max(self.background.len());
        self.foreground.resize(length, 0.0);
        self.background.resize(length, 0.0);
        if compresses {
            for (background, foreground) in self
                .background
                .chunks_exact_mut(self.channels)
                .zip(self.foreground.chunks_exact(self.channels))
            {
                let gain = self.compressor.gain(peak(foreground));
                for sample in background {
                    *sample *= gain;
                }
            }
        }
        add(&self.background, &mut self.foreground);
        self.duck.apply(ducked, &mut self.foreground, self.channels);
        if parts.len() > 1 || !self.limiter.at_rest() {
            self.limiter.limit(&mut self.foreground, self.channels);
        }
        let mut bytes = Vec::new();
        self.encoder.encode(&self.foreground, quantize, &mut bytes);
        bytes
    }
}

fn add(samples: &[f64], sum: &mut Vec<f64>) {
    if sum.len() < samples.len() {
        sum.resize(samples.len(), 0.0);
    }
    sum.iter_mut()
        .zip(samples)
        .for_each(|(sum, sample)| *sum += sample);
}

fn peak(frame: &[f64]) -> f64 {
    frame
        .iter()
        .fold(0.0, |peak, sample| peak.max(sample.abs()))
}
