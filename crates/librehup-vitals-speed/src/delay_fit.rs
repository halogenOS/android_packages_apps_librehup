// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::iter;
use std::time::Duration;

use crate::device_speed_record::DeviceSpeedRecord;
use crate::reading_step::ReadingStep;
use crate::time::Moment;
use crate::window::Timed;

const STEP: Duration = Duration::from_millis(50);
const LONGEST_INTERVAL: Duration = Duration::from_secs(3);
const COVER_MARGIN: Duration = Duration::from_millis(200);
const FORGETTING: Duration = Duration::from_secs(120);
const AGE_SPREAD_FLOOR: Duration = Duration::from_millis(30);
const AGE_SPREAD_LIMIT: Duration = Duration::from_millis(600);
const MINIMUM_WEIGHT: f64 = 5.0;
const MINIMUM_CURVE: f64 = 1e-9;
const MINIMUM_SQUARED_ACCELERATION: f64 = 0.05;
const SCALE_PRIOR_SPREAD: f64 = 0.05;
const DRIFT_PRIOR_SPREAD: f64 = 0.05;

#[derive(Clone, Copy, Debug)]
pub(crate) struct DelayPrior {
    pub longest: Duration,
    pub delay: Duration,
    pub spread: Duration,
    pub floor_spread: f64,
}

#[derive(Clone, Copy, Debug)]
struct Interval {
    forgetting: f64,
    device_change: f64,
    seconds: f64,
    change: f64,
    squared_acceleration: f64,
}

#[derive(Clone, Copy, Debug)]
struct Candidate {
    delay: Duration,
    prior_score: f64,
    device_squares: f64,
    device_times_interval: f64,
    interval_squares: f64,
    device_times_change: f64,
    interval_times_change: f64,
    change_squares: f64,
    squared_accelerations: f64,
}

#[derive(Clone, Copy, Debug)]
struct Score {
    value: f64,
    noise: f64,
}

impl Candidate {
    fn new(delay: Duration, prior: DelayPrior) -> Self {
        let share = (delay.as_secs_f64() - prior.delay.as_secs_f64()) / prior.spread.as_secs_f64();
        Self {
            delay,
            prior_score: 0.5 * share * share,
            device_squares: 0.0,
            device_times_interval: 0.0,
            interval_squares: 0.0,
            device_times_change: 0.0,
            interval_times_change: 0.0,
            change_squares: 0.0,
            squared_accelerations: 0.0,
        }
    }

    fn add(&mut self, interval: Interval) {
        let Interval {
            forgetting,
            device_change,
            seconds,
            change,
            squared_acceleration,
        } = interval;
        let drift = -seconds;
        self.device_squares = forgetting * self.device_squares + device_change * device_change;
        self.device_times_interval =
            forgetting * self.device_times_interval + device_change * drift;
        self.interval_squares = forgetting * self.interval_squares + drift * drift;
        self.device_times_change = forgetting * self.device_times_change + device_change * change;
        self.interval_times_change = forgetting * self.interval_times_change + drift * change;
        self.change_squares = forgetting * self.change_squares + change * change;
        self.squared_accelerations = forgetting * self.squared_accelerations + squared_acceleration;
    }

    fn score(&self, weight: f64, floor: f64, scale: f64) -> Score {
        let scale_weight = floor / (SCALE_PRIOR_SPREAD * SCALE_PRIOR_SPREAD);
        let drift_weight = floor / (DRIFT_PRIOR_SPREAD * DRIFT_PRIOR_SPREAD);
        let first = self.device_squares + scale_weight;
        let second = self.interval_squares + drift_weight;
        let first_target = self.device_times_change + scale_weight * scale;
        let determinant = first * second - self.device_times_interval * self.device_times_interval;
        let fitted_scale = (first_target * second
            - self.device_times_interval * self.interval_times_change)
            / determinant;
        let fitted_drift = (first * self.interval_times_change
            - self.device_times_interval * first_target)
            / determinant;
        let explained = first_target * fitted_scale + self.interval_times_change * fitted_drift;
        let residual = (self.change_squares + scale_weight * scale * scale - explained).max(0.0);
        let noise = residual / weight;
        let level = noise.max(floor);
        Score {
            value: 0.5 * weight * level.ln() + residual / (2.0 * level) + self.prior_score,
            noise,
        }
    }
}

#[derive(Debug)]
pub(crate) struct DelayFit {
    prior: DelayPrior,
    candidates: Vec<Candidate>,
    previous: Option<Timed<f64>>,
    last_at: Option<Moment>,
    weight: f64,
    delay: Duration,
    spread: Duration,
    age_spread: Duration,
}

impl DelayFit {
    pub(crate) fn new(prior: DelayPrior) -> Self {
        let candidates = iter::successors(Some(Duration::ZERO), |delay| delay.checked_add(STEP))
            .take_while(|delay| *delay <= prior.longest)
            .map(|delay| Candidate::new(delay, prior))
            .collect();
        Self {
            prior,
            candidates,
            previous: None,
            last_at: None,
            weight: 0.0,
            delay: prior.delay,
            spread: prior.spread,
            age_spread: AGE_SPREAD_FLOOR,
        }
    }

    pub(crate) const fn delay(&self) -> Duration {
        self.delay
    }

    pub(crate) const fn age_spread(&self) -> Duration {
        self.age_spread
    }

    pub(crate) fn time_spread(&self) -> f64 {
        self.spread
            .as_secs_f64()
            .hypot(self.age_spread.as_secs_f64())
    }

    pub(crate) fn interrupt(&mut self) {
        self.previous = None;
    }

    pub(crate) fn add(
        &mut self,
        sent: Moment,
        speed: f64,
        record: &DeviceSpeedRecord,
        scale: f64,
        step: Option<ReadingStep>,
    ) {
        let before = self.previous.replace(Timed {
            at: sent,
            value: speed,
        });
        let Some(before) =
            before.filter(|before| sent - before.at <= LONGEST_INTERVAL.as_secs_f64())
        else {
            return;
        };
        let (Some(shortest), Some(longest)) = (self.candidates.first(), self.candidates.last())
        else {
            return;
        };
        if !record.covers(before.at - longest.delay - COVER_MARGIN)
            || !record.covers(sent - shortest.delay)
        {
            return;
        }
        let forgetting = self.last_at.map_or(1.0, |last| {
            (-(sent - last) / FORGETTING.as_secs_f64()).exp()
        });
        self.last_at = Some(sent);
        for candidate in &mut self.candidates {
            let (start, end) = (before.at - candidate.delay, sent - candidate.delay);
            let (at_start, at_end) = (record.acceleration_at(start), record.acceleration_at(end));
            candidate.add(Interval {
                forgetting,
                device_change: record.speed_at(end) - record.speed_at(start),
                seconds: sent - before.at,
                change: speed - before.value,
                squared_acceleration: scale * scale * (at_end * at_end + at_start * at_start),
            });
        }
        self.weight = forgetting * self.weight + 1.0;
        if self.weight >= MINIMUM_WEIGHT {
            self.refit(scale, step);
        }
    }

    fn refit(&mut self, scale: f64, step: Option<ReadingStep>) {
        let rounding = step.map_or(0.0, ReadingStep::rounding_spread);
        let floor = 2.0 * (rounding * rounding + self.prior.floor_spread * self.prior.floor_spread);
        let scores: Vec<Score> = (self.candidates.iter())
            .map(|candidate| candidate.score(self.weight, floor, scale))
            .collect();
        let Some((best, score)) = (scores.iter().enumerate())
            .min_by(|(_, first), (_, second)| first.value.total_cmp(&second.value))
        else {
            return;
        };
        let Some(candidate) = self.candidates.get(best) else {
            return;
        };
        let mut delay = candidate.delay.as_secs_f64();
        self.spread = self.prior.spread;
        if let (Some(left), Some(right)) = (
            best.checked_sub(1).and_then(|left| scores.get(left)),
            scores.get(best + 1),
        ) {
            let curve = left.value - 2.0 * score.value + right.value;
            if curve > MINIMUM_CURVE {
                delay += STEP.as_secs_f64() * (0.5 * (left.value - right.value) / curve);
                self.spread = self.prior.spread.min(STEP.div_f64(curve.sqrt()));
            }
        }
        self.delay = Duration::from_secs_f64(delay.max(0.0));
        let mean_squared_acceleration = candidate.squared_accelerations / self.weight;
        if mean_squared_acceleration > MINIMUM_SQUARED_ACCELERATION {
            let age_variance = ((score.noise - floor) / mean_squared_acceleration).max(0.0);
            self.age_spread = Duration::from_secs_f64(age_variance.sqrt())
                .clamp(AGE_SPREAD_FLOOR, AGE_SPREAD_LIMIT);
        }
    }
}

#[cfg(test)]
mod tests;
