// SPDX-License-Identifier: GPL-3.0-only
use librehup_audio_format::VehicleEncoding;
use num_traits::ToPrimitive;

use crate::dither::Dither;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Quantize {
    Exact,
    Dither,
}

impl Quantize {
    #[must_use]
    pub const fn joined(self, other: Self) -> Self {
        match (self, other) {
            (Self::Exact, Self::Exact) => Self::Exact,
            (Self::Dither, _) | (_, Self::Dither) => Self::Dither,
        }
    }
}

pub fn encode_float(samples: &[f64], bytes: &mut Vec<u8>) {
    for sample in samples {
        bytes.extend_from_slice(&sample.to_f32().unwrap_or(0.0).to_le_bytes());
    }
}

#[derive(Debug)]
pub struct Encoder {
    width: usize,
    highest: i32,
    dither: Dither,
}

impl Encoder {
    #[must_use]
    pub fn new(encoding: VehicleEncoding) -> Self {
        let width = usize::from(encoding.bytes());
        Self {
            width,
            highest: i32::MAX >> (32 - 8 * width),
            dither: Dither::default(),
        }
    }

    pub fn encode(&mut self, samples: &[f64], quantize: Quantize, bytes: &mut Vec<u8>) {
        let full_scale = f64::from(self.highest) + 1.0;
        for sample in samples {
            let scaled = sample * full_scale;
            let step = match quantize {
                Quantize::Exact => scaled.round(),
                Quantize::Dither => (scaled + self.dither.next()).round(),
            };
            bytes.extend_from_slice(&self.saturate(step).to_le_bytes()[..self.width]);
        }
    }

    fn saturate(&self, step: f64) -> i32 {
        let lowest = !self.highest;
        step.to_i32().map_or(
            if step.is_sign_negative() {
                lowest
            } else {
                self.highest
            },
            |step| step.clamp(lowest, self.highest),
        )
    }
}
