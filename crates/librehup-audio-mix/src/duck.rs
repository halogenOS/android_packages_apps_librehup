// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

#[cfg(test)]
mod tests;

const DUCKED_GAIN: f64 = 0.2;
const DUCK_RAMP: Duration = Duration::from_millis(500);

#[derive(Debug)]
pub(crate) struct Duck {
    lowered: Option<f64>,
    step: f64,
}

impl Duck {
    pub(crate) fn new(sample_rate: u32) -> Self {
        Self {
            lowered: None,
            step: (1.0 - DUCKED_GAIN) / (DUCK_RAMP.as_secs_f64() * f64::from(sample_rate)),
        }
    }

    pub(crate) const fn at_rest(&self) -> bool {
        self.lowered.is_none()
    }

    pub(crate) fn apply(&mut self, ducked: bool, samples: &mut [f64], channels: usize) {
        if !ducked && self.at_rest() {
            return;
        }
        let target = if ducked { DUCKED_GAIN } else { 1.0 };
        for frame in samples.chunks_exact_mut(channels) {
            let gain = self.lowered.unwrap_or(1.0);
            let gain = gain + (target - gain).clamp(-self.step, self.step);
            self.lowered = (gain < 1.0).then_some(gain);
            for sample in frame {
                *sample *= gain;
            }
        }
    }
}
