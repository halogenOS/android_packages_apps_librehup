// SPDX-License-Identifier: GPL-3.0-only
use std::f64::consts::PI;
use std::num::TryFromIntError;

#[cfg(test)]
mod tests;

const FILTER_SPAN: u32 = 128;

const FILTER_CUTOFF: f64 = 0.94;

const KAISER_BETA: f64 = 16.0;

const MAX_PHASES: u32 = 1024;

const BESSEL_TERMS: u32 = 40;

#[derive(Debug)]
pub(crate) struct Kernel {
    radius: usize,
    taps: usize,
    phases: Phases,
    rows: Vec<f64>,
    held: usize,
    to: u32,
    step: Step,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Phases {
    Exact { count: u32 },
    Interpolated { count: u32 },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Phase {
    held: usize,
    rest: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct NextFrame {
    pub(crate) phase: Phase,
    pub(crate) frames_passed: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Step {
    frames: usize,
    held: usize,
    rest: u32,
}

impl Phase {
    pub(crate) const START: Self = Self { held: 0, rest: 0 };
}

impl Kernel {
    pub(crate) fn new(from: u32, to: u32) -> Result<Self, TryFromIntError> {
        let radius = radius(from, to)?;
        let cutoff = cutoff(from, to);
        let phases = Phases::new(from, to)?;
        let rows = phases
            .fractions()
            .into_iter()
            .flat_map(|fraction| row(fraction, radius, cutoff))
            .collect();
        let held = phases.count();
        let past_frames = u64::from(from % to) * u64::from(held);
        Ok(Self {
            radius: usize::try_from(radius)?,
            taps: usize::try_from(2 * radius + 1)?,
            phases,
            rows,
            held: usize::try_from(held)?,
            to,
            step: Step {
                frames: usize::try_from(from / to)?,
                held: usize::try_from(past_frames / u64::from(to))?,
                rest: u32::try_from(past_frames % u64::from(to))?,
            },
        })
    }

    pub(crate) const fn radius(&self) -> usize {
        self.radius
    }

    pub(crate) fn weights(&self, phase: Phase, weights: &mut Vec<f64>) {
        weights.clear();
        match self.phases {
            Phases::Exact { .. } => weights.extend_from_slice(self.row(phase.held)),
            Phases::Interpolated { .. } => {
                let factors = lagrange_factors(f64::from(phase.rest) / f64::from(self.to));
                let rows = [0, 1, 2, 3].map(|offset| self.row(phase.held + offset));
                weights.extend((0..self.taps).map(|tap| {
                    rows.iter()
                        .zip(factors)
                        .map(|(row, factor)| row[tap] * factor)
                        .sum::<f64>()
                }));
            }
        }
    }

    pub(crate) const fn next(&self, phase: Phase) -> NextFrame {
        let mut held = phase.held + self.step.held;
        let mut rest = phase.rest + self.step.rest;
        if rest >= self.to {
            rest -= self.to;
            held += 1;
        }
        let mut frames = self.step.frames;
        if held >= self.held {
            held -= self.held;
            frames += 1;
        }
        NextFrame {
            phase: Phase { held, rest },
            frames_passed: frames,
        }
    }

    fn row(&self, index: usize) -> &[f64] {
        let start = index * self.taps;
        &self.rows[start..start + self.taps]
    }
}

impl Phases {
    fn new(from: u32, to: u32) -> Result<Self, TryFromIntError> {
        let common = greatest_common_divisor(from, to);
        let exact = to / common;
        let budget = u32::try_from(
            (u64::from(MAX_PHASES) * u64::from(to))
                .div_ceil(u64::from(from))
                .min(u64::from(MAX_PHASES)),
        )?;
        Ok(if exact <= budget {
            Self::Exact { count: exact }
        } else {
            Self::Interpolated { count: budget }
        })
    }

    const fn count(self) -> u32 {
        match self {
            Self::Exact { count } | Self::Interpolated { count } => count,
        }
    }

    fn fractions(self) -> Vec<f64> {
        match self {
            Self::Exact { count } => (0..count)
                .map(|phase| f64::from(phase) / f64::from(count))
                .collect(),
            Self::Interpolated { count } => (0..count + 3)
                .map(|phase| (f64::from(phase) - 1.0) / f64::from(count))
                .collect(),
        }
    }
}

fn row(fraction: f64, radius: u32, cutoff: f64) -> Vec<f64> {
    let mut weights: Vec<f64> = (0..=2 * radius)
        .map(|tap| f64::from(tap) - f64::from(radius) - fraction)
        .map(|distance| weight(distance, cutoff, radius))
        .collect();
    let sum: f64 = weights.iter().sum();
    for weight in &mut weights {
        *weight /= sum;
    }
    weights
}

pub(crate) fn weight(distance: f64, cutoff: f64, radius: u32) -> f64 {
    let position = distance / f64::from(radius);
    if position.abs() > 1.0 {
        return 0.0;
    }
    let phase = PI * distance * cutoff;
    let sinc = if phase == 0.0 {
        cutoff
    } else {
        cutoff * phase.sin() / phase
    };
    let window = bessel_i0(KAISER_BETA * (1.0 - position * position).sqrt()) - 1.0;
    sinc * window / (bessel_i0(KAISER_BETA) - 1.0)
}

fn bessel_i0(argument: f64) -> f64 {
    let quarter_square = argument * argument / 4.0;
    (1..=BESSEL_TERMS)
        .scan(1.0, |term, k| {
            *term *= quarter_square / f64::from(k * k);
            Some(*term)
        })
        .fold(1.0, |sum, term| sum + term)
}

fn lagrange_factors(past_second_row: f64) -> [f64; 4] {
    let t = past_second_row;
    [
        -t * (t - 1.0) * (t - 2.0) / 6.0,
        (t + 1.0) * (t - 1.0) * (t - 2.0) / 2.0,
        -(t + 1.0) * t * (t - 2.0) / 2.0,
        (t + 1.0) * t * (t - 1.0) / 6.0,
    ]
}

pub(crate) fn radius(from: u32, to: u32) -> Result<u32, TryFromIntError> {
    let widened = (u64::from(FILTER_SPAN) * u64::from(from)).div_ceil(u64::from(to));
    u32::try_from(widened.max(u64::from(FILTER_SPAN)))
}

pub(crate) fn cutoff(from: u32, to: u32) -> f64 {
    (f64::from(to) / f64::from(from)).min(1.0) * FILTER_CUTOFF
}

const fn greatest_common_divisor(a: u32, b: u32) -> u32 {
    if b == 0 {
        a
    } else {
        greatest_common_divisor(b, a % b)
    }
}
