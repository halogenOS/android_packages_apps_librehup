// SPDX-License-Identifier: GPL-3.0-only
use librehup_audio_convert::{Quantize, decode_scaled};

use crate::pending::Pending;
use crate::{ContractBreach, Converter, Gain, PcmFormat, VehicleFormat};

#[derive(Debug)]
pub(crate) struct SamplePath<C> {
    route: Route<C>,
    input: Vec<u8>,
}

#[derive(Debug)]
enum Route<C> {
    Unchanged(PcmFormat),
    Converted(C),
}

impl<C: Converter> SamplePath<C> {
    pub(crate) fn new(from: PcmFormat, to: VehicleFormat) -> Result<Self, C::Error> {
        let route = if from == to.pcm() {
            Route::Unchanged(from)
        } else {
            Route::Converted(C::new(from, to)?)
        };
        Ok(Self {
            route,
            input: Vec::new(),
        })
    }

    pub(crate) fn take(
        &mut self,
        copy: impl FnOnce(&mut Vec<u8>) -> Result<(), ContractBreach>,
        gain: Gain,
        pending: &mut Pending,
    ) -> Result<(), ContractBreach> {
        self.input.clear();
        copy(&mut self.input)?;
        self.convert_input(gain, pending);
        Ok(())
    }

    pub(crate) fn take_untouched(&mut self, bytes: &[u8], pending: &mut Pending) {
        self.input.clear();
        self.input.extend_from_slice(bytes);
        self.convert_input(Gain::UNITY, pending);
    }

    fn convert_input(&mut self, gain: Gain, pending: &mut Pending) {
        match &mut self.route {
            Route::Unchanged(_) if gain == Gain::UNITY => pending.push_untouched(&self.input),
            Route::Unchanged(format) => pending.extend_floats(Quantize::Dither, |samples| {
                decode_scaled(*format, &self.input, gain, samples);
            }),
            Route::Converted(converter) => {
                let quantize = if gain == Gain::UNITY {
                    converter.quantize()
                } else {
                    Quantize::Dither
                };
                pending.extend_floats(quantize, |samples| {
                    converter.convert(&self.input, gain, samples);
                });
            }
        }
    }

    pub(crate) fn finish(&mut self, pending: &mut Pending) {
        match &mut self.route {
            Route::Unchanged(_) => {}
            Route::Converted(converter) => {
                pending.extend_floats(converter.quantize(), |samples| converter.finish(samples));
            }
        }
    }
}
