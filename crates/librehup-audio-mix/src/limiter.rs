// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use crate::settle::Settled;
use crate::time_constant::share_kept_per_frame;

#[cfg(test)]
mod tests;

const CEILING: f64 = 0.9999;
const RELEASE: Duration = Duration::from_millis(100);

#[derive(Debug)]
pub(crate) struct Limiter {
    lowered: Option<f64>,
    release: f64,
    settled: Settled,
}

impl Limiter {
    pub(crate) fn new(sample_rate: u32, settled: Settled) -> Self {
        Self {
            lowered: None,
            release: share_kept_per_frame(RELEASE, sample_rate),
            settled,
        }
    }

    pub(crate) const fn at_rest(&self) -> bool {
        self.lowered.is_none()
    }

    pub(crate) fn limit(&mut self, samples: &mut [f64], channels: usize) {
        for frame in samples.chunks_exact_mut(channels) {
            let peak = frame
                .iter()
                .fold(0.0_f64, |peak, sample| peak.max(sample.abs()));
            let target = CEILING / peak.max(CEILING);
            let gain = match self.lowered {
                Some(gain) if target >= gain => self.release * gain + (1.0 - self.release) * target,
                Some(_) | None => target,
            };
            self.lowered = (!self.settled.settles(gain)).then_some(gain);
            let gain = self.lowered.unwrap_or(1.0);
            for sample in frame {
                *sample *= gain;
            }
        }
    }
}
