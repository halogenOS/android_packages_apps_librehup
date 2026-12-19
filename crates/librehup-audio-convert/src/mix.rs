// SPDX-License-Identifier: GPL-3.0-only
use std::f64::consts::FRAC_1_SQRT_2;

use librehup_audio_format::{ChannelLayout, ChannelPosition, VehicleChannels};

#[cfg(test)]
mod tests;

fn stereo_gains(position: ChannelPosition) -> [f64; 2] {
    match position {
        ChannelPosition::FrontLeft => [1.0, 0.0],
        ChannelPosition::FrontRight => [0.0, 1.0],
        ChannelPosition::FrontCenter | ChannelPosition::BackCenter => {
            [FRAC_1_SQRT_2, FRAC_1_SQRT_2]
        }
        ChannelPosition::LowFrequency => [0.0, 0.0],
        ChannelPosition::BackLeft
        | ChannelPosition::FrontLeftOfCenter
        | ChannelPosition::SideLeft => [FRAC_1_SQRT_2, 0.0],
        ChannelPosition::BackRight
        | ChannelPosition::FrontRightOfCenter
        | ChannelPosition::SideRight => [0.0, FRAC_1_SQRT_2],
    }
}

#[derive(Debug)]
pub(crate) struct Mix {
    sources: usize,
    gains: Vec<Vec<f64>>,
    keeps_samples: bool,
}

impl Mix {
    pub(crate) fn new(from: ChannelLayout, to: VehicleChannels) -> Self {
        let sources = match from.positions().as_slice() {
            [_] => vec![[1.0, 1.0]],
            positions => positions.iter().copied().map(stereo_gains).collect(),
        };
        let mut gains: Vec<Vec<f64>> = match to {
            VehicleChannels::Mono => vec![
                sources
                    .iter()
                    .map(|[left, right]| (left + right) / 2.0)
                    .collect(),
            ],
            VehicleChannels::Stereo => vec![
                sources.iter().map(|[left, _]| *left).collect(),
                sources.iter().map(|[_, right]| *right).collect(),
            ],
        };
        let loudest = gains
            .iter()
            .map(|row| row.iter().sum::<f64>())
            .fold(1.0, f64::max);
        gains.iter_mut().flatten().for_each(|gain| *gain /= loudest);
        Self {
            sources: sources.len(),
            gains,
            keeps_samples: from.count() == 1 || from == ChannelLayout::from(to),
        }
    }

    pub(crate) fn apply(&self, input: &[f64], output: &mut Vec<f64>) {
        for frame in input.chunks_exact(self.sources) {
            output.extend(self.gains.iter().map(|row| {
                row.iter()
                    .zip(frame)
                    .map(|(gain, sample)| gain * sample)
                    .sum::<f64>()
            }));
        }
    }

    pub(crate) const fn keeps_samples(&self) -> bool {
        self.keeps_samples
    }

    pub(crate) const fn channels(&self) -> usize {
        self.gains.len()
    }
}
