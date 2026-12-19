// SPDX-License-Identifier: GPL-3.0-only
use std::num::TryFromIntError;

use crate::kernel::{Kernel, Phase};

#[cfg(test)]
mod tests;

#[derive(Debug)]
pub(crate) enum Resampling {
    Kept,
    Resampled(Box<Resampler>),
}

impl Resampling {
    pub(crate) fn new(from: u32, to: u32, channels: usize) -> Result<Self, TryFromIntError> {
        Ok(if from == to {
            Self::Kept
        } else {
            Self::Resampled(Box::new(Resampler::new(from, to, channels)?))
        })
    }

    pub(crate) const fn keeps_samples(&self) -> bool {
        matches!(self, Self::Kept)
    }

    pub(crate) fn push(&mut self, input: &[f64], output: &mut Vec<f64>) {
        match self {
            Self::Kept => output.extend_from_slice(input),
            Self::Resampled(resampler) => resampler.push(input, output),
        }
    }

    pub(crate) fn finish(&mut self, output: &mut Vec<f64>) {
        match self {
            Self::Kept => {}
            Self::Resampled(resampler) => resampler.finish(output),
        }
    }
}

#[derive(Debug)]
pub(crate) struct Resampler {
    kernel: Kernel,
    channels: usize,
    frames: Vec<f64>,
    centre: usize,
    phase: Phase,
    weights: Vec<f64>,
}

impl Resampler {
    fn new(from: u32, to: u32, channels: usize) -> Result<Self, TryFromIntError> {
        let mut resampler = Self {
            kernel: Kernel::new(from, to)?,
            channels,
            frames: Vec::new(),
            centre: 0,
            phase: Phase::START,
            weights: Vec::new(),
        };
        resampler.start();
        Ok(resampler)
    }

    fn push(&mut self, input: &[f64], output: &mut Vec<f64>) {
        self.frames.extend_from_slice(input);
        let radius = self.kernel.radius();
        while self.centre + radius < self.buffered() {
            self.emit(output);
        }
        let passed = (self.centre - radius) * self.channels;
        drop(self.frames.drain(..passed));
        self.centre = radius;
    }

    fn finish(&mut self, output: &mut Vec<f64>) {
        let end = self.buffered();
        self.frames
            .resize((end + self.kernel.radius()) * self.channels, 0.0);
        while self.centre < end {
            self.emit(output);
        }
        self.start();
    }

    fn start(&mut self) {
        let radius = self.kernel.radius();
        self.frames.clear();
        self.frames.resize(radius * self.channels, 0.0);
        self.centre = radius;
        self.phase = Phase::START;
    }

    fn buffered(&self) -> usize {
        self.frames.len() / self.channels
    }

    fn emit(&mut self, output: &mut Vec<f64>) {
        self.kernel.weights(self.phase, &mut self.weights);
        let start = (self.centre - self.kernel.radius()) * self.channels;
        let window = &self.frames[start..start + self.weights.len() * self.channels];
        output.extend((0..self.channels).map(|channel| {
            self.weights
                .iter()
                .zip(window.iter().skip(channel).step_by(self.channels))
                .map(|(weight, sample)| weight * sample)
                .sum::<f64>()
        }));
        let next = self.kernel.next(self.phase);
        self.phase = next.phase;
        self.centre += next.frames_passed;
    }
}
