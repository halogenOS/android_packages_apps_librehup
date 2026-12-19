// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use crate::matrix::Matrix;
use crate::measurement::LARGEST_ACCELERATION;
use crate::time::Moment;
use crate::track::Track;

const LAG: Duration = Duration::from_secs(3);
const FADE: Duration = Duration::from_secs(3);
const JERK: f64 = 1.5;
const START_ACCELERATION_VARIANCE: f64 = 1.0;
const STANDSTILL_SPREAD: f64 = 0.02;

const SPEED: usize = 0;
const ACCELERATION: usize = 1;

#[derive(Clone, Copy, Debug)]
struct Estimate {
    at: Moment,
    values: Matrix<2, 1>,
    covariance: Matrix<2, 2>,
}

impl Estimate {
    fn speed(&self) -> f64 {
        self.values[(SPEED, 0)]
    }

    fn speed_spread(&self) -> f64 {
        self.covariance[(SPEED, SPEED)].sqrt()
    }

    fn track(&self) -> Track {
        Track {
            at: self.at,
            speed: self.speed(),
            acceleration: self.values[(ACCELERATION, 0)],
        }
    }

    fn propagated(&self, to: Moment) -> Self {
        let step = to - self.at;
        if step <= 0.0 {
            return *self;
        }
        let fade_time = FADE.as_secs_f64();
        let fade = (-step / fade_time).exp();
        let mut transition = Matrix::<2, 2>::identity();
        transition[(SPEED, ACCELERATION)] = fade_time * (1.0 - fade);
        transition[(ACCELERATION, ACCELERATION)] = fade;
        let noise = Matrix::from_fn(|row, column| match (row, column) {
            (SPEED, SPEED) => JERK * step.powi(3) / 3.0,
            (ACCELERATION, ACCELERATION) => JERK * step,
            _ => JERK * step * step / 2.0,
        });
        Self {
            at: to,
            values: transition * self.values,
            covariance: transition * self.covariance * transition.transposed() + noise,
        }
    }

    fn updated(&self, index: usize, value: f64, spread: f64) -> Self {
        let mut sensitivity = Matrix::<1, 2>::ZERO;
        sensitivity[(0, index)] = 1.0;
        let noise = Matrix::diagonal([spread * spread]);
        let Some(conditioning) = self.covariance.conditioned_on(&sensitivity, &noise) else {
            return *self;
        };
        Self {
            values: self.values + conditioning.gain * (value - self.values[(index, 0)]),
            covariance: conditioning.covariance,
            ..*self
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Input {
    Reading { at: Moment, speed: f64, spread: f64 },
    Standstill(Moment),
}

impl Input {
    const fn at(self) -> Moment {
        match self {
            Self::Reading { at, .. } | Self::Standstill(at) => at,
        }
    }

    fn applied_to(self, estimate: &Estimate) -> Estimate {
        let estimate = estimate.propagated(self.at());
        match self {
            Self::Reading { speed, spread, .. } => estimate.updated(SPEED, speed, spread),
            Self::Standstill(_) => estimate.updated(SPEED, 0.0, STANDSTILL_SPREAD).updated(
                ACCELERATION,
                0.0,
                STANDSTILL_SPREAD,
            ),
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct ReadingPredictor {
    committed: Option<Estimate>,
    pending: Vec<Input>,
}

impl ReadingPredictor {
    pub(crate) fn add_reading(&mut self, at: Moment, speed: f64, spread: f64) {
        let Some(start) = self.committed else {
            self.start_at(at, speed, spread);
            return;
        };
        if at < start.at {
            return;
        }
        let before = self.applied_up_to(&start, at);
        let reach = LARGEST_ACCELERATION * (at - before.at) + spread + before.speed_spread();
        if (speed - before.speed()).abs() > reach {
            self.start_at(at, speed, spread);
        } else {
            self.add(Input::Reading { at, speed, spread });
        }
    }

    pub(crate) fn start_at(&mut self, at: Moment, speed: f64, spread: f64) {
        self.committed = Some(Estimate {
            at,
            values: Matrix::column([speed, 0.0]),
            covariance: Matrix::diagonal([spread * spread, START_ACCELERATION_VARIANCE]),
        });
        self.pending.clear();
    }

    pub(crate) fn add_standstill(&mut self, at: Moment) {
        if self.committed.is_some() {
            self.add(Input::Standstill(at));
        }
    }

    pub(crate) fn commit(&mut self, now: Moment) {
        let Some(mut estimate) = self.committed else {
            return;
        };
        let due = (self.pending).partition_point(|input| input.at() <= now - LAG);
        for input in self.pending.drain(..due) {
            estimate = input.applied_to(&estimate);
        }
        self.committed = Some(estimate);
    }

    pub(crate) fn estimate_at(&self, now: Moment) -> Option<Track> {
        let committed = self.committed?;
        Some(self.applied_up_to(&committed, now).propagated(now).track())
    }

    fn applied_up_to(&self, start: &Estimate, at: Moment) -> Estimate {
        (self.pending.iter())
            .take_while(|input| input.at() <= at)
            .fold(*start, |estimate, input| input.applied_to(&estimate))
    }

    fn add(&mut self, input: Input) {
        let Some(estimate) = self.committed else {
            return;
        };
        if input.at() < estimate.at {
            return;
        }
        let position = (self.pending).partition_point(|waiting| waiting.at() <= input.at());
        self.pending.insert(position, input);
        self.commit(input.at());
    }
}

#[cfg(test)]
mod tests;
