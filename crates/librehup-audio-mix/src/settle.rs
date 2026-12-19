// SPDX-License-Identifier: GPL-3.0-only
use librehup_audio_format::VehicleEncoding;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Settled {
    half_step_of_full_scale: f64,
}

impl Settled {
    pub(crate) fn of(encoding: VehicleEncoding) -> Self {
        let bits = 8 * i32::from(encoding.bytes());
        Self {
            half_step_of_full_scale: 2.0_f64.powi(-bits),
        }
    }

    pub(crate) fn settles(self, gain: f64) -> bool {
        (1.0 - gain).abs() < self.half_step_of_full_scale
    }
}
