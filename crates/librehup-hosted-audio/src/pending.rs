// SPDX-License-Identifier: GPL-3.0-only
use std::mem;

use librehup_audio_convert::{Quantize, decode_scaled};
use librehup_audio_mix::VehicleSamples;

use crate::{Gain, VehicleFormat};

#[cfg(test)]
mod tests;

#[derive(Debug)]
pub(crate) struct Pending {
    vehicle: VehicleFormat,
    samples: VehicleSamples,
}

impl Pending {
    pub(crate) const fn new(vehicle: VehicleFormat) -> Self {
        Self {
            vehicle,
            samples: VehicleSamples::Untouched(Vec::new()),
        }
    }

    pub(crate) const fn vehicle(&self) -> VehicleFormat {
        self.vehicle
    }

    pub(crate) fn is_empty(&self) -> bool {
        match &self.samples {
            VehicleSamples::Untouched(bytes) => bytes.is_empty(),
            VehicleSamples::Float { samples, .. } => samples.is_empty(),
        }
    }

    pub(crate) fn push(&mut self, samples: VehicleSamples) {
        match samples {
            VehicleSamples::Untouched(bytes) => self.push_untouched(&bytes),
            VehicleSamples::Float { samples, quantize } => {
                self.extend_floats(quantize, |held| held.extend(samples));
            }
        }
    }

    pub(crate) fn into_samples(self) -> VehicleSamples {
        self.samples
    }

    pub(crate) fn push_untouched(&mut self, bytes: &[u8]) {
        match &mut self.samples {
            VehicleSamples::Untouched(untouched) => untouched.extend_from_slice(bytes),
            VehicleSamples::Float { samples, .. } if samples.is_empty() => {
                self.samples = VehicleSamples::Untouched(bytes.to_vec());
            }
            VehicleSamples::Float { samples, .. } => {
                decode_scaled(self.vehicle.pcm(), bytes, Gain::UNITY, samples);
            }
        }
    }

    pub(crate) fn extend_floats(&mut self, quantize: Quantize, extend: impl FnOnce(&mut Vec<f64>)) {
        match &mut self.samples {
            VehicleSamples::Float {
                samples,
                quantize: held,
            } => {
                *held = if samples.is_empty() {
                    quantize
                } else {
                    held.joined(quantize)
                };
                extend(samples);
            }
            VehicleSamples::Untouched(bytes) => {
                let mut samples = Vec::new();
                decode_scaled(self.vehicle.pcm(), bytes, Gain::UNITY, &mut samples);
                extend(&mut samples);
                self.samples = VehicleSamples::Float { samples, quantize };
            }
        }
    }

    pub(crate) fn take_packet(&mut self) -> Option<VehicleSamples> {
        match &mut self.samples {
            VehicleSamples::Untouched(bytes) => {
                let length = self.vehicle.bytes_in_packet();
                (bytes.len() >= length)
                    .then(|| VehicleSamples::Untouched(bytes.drain(..length).collect()))
            }
            VehicleSamples::Float { samples, quantize } => {
                let length = self.vehicle.samples_in_packet();
                (samples.len() >= length).then(|| VehicleSamples::Float {
                    samples: samples.drain(..length).collect(),
                    quantize: *quantize,
                })
            }
        }
    }

    pub(crate) fn take_padded(&mut self) -> Option<VehicleSamples> {
        if self.is_empty() {
            return None;
        }
        Some(
            match mem::replace(&mut self.samples, VehicleSamples::Untouched(Vec::new())) {
                VehicleSamples::Untouched(mut bytes) => {
                    bytes.resize(self.vehicle.bytes_in_packet(), 0);
                    VehicleSamples::Untouched(bytes)
                }
                VehicleSamples::Float {
                    mut samples,
                    quantize,
                } => {
                    samples.resize(self.vehicle.samples_in_packet(), 0.0);
                    VehicleSamples::Float { samples, quantize }
                }
            },
        )
    }
}
