// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use crate::device_sample::DeviceSample;
use crate::filter_state::{FilterState, HEADING_SPEED};
use crate::gear_log::GearLog;
use crate::measurement::{Applied, Measurement, Reading};
use crate::numbers::real;
use crate::time::Moment;
use crate::vector::Vector3;
use crate::window::{AtMoment, Before, TimedWindow};

const KEPT: Duration = Duration::from_secs(6);
const SIDEWAYS_PERIOD: Duration = Duration::from_millis(100);
const SIDEWAYS_SPEED: f64 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SampleMean {
    pub force: Vector3,
    pub rate: Vector3,
    pub up: Option<Vector3>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SampleTurns {
    pub hand: Option<f64>,
    pub against_travel: f64,
}

#[derive(Clone, Copy, Debug)]
struct Attached {
    index: usize,
    position: usize,
}

#[derive(Debug)]
struct Entry {
    sample: DeviceSample,
    turns: SampleTurns,
    prior: Option<FilterState>,
    measurements: Vec<Measurement>,
}

impl Entry {
    const fn hand_moving(&self) -> bool {
        self.turns.hand.is_some()
    }

    fn propagate_from(&mut self, state: &FilterState) -> FilterState {
        let prior = state.propagated(&self.sample, self.turns.hand, self.turns.against_travel);
        self.prior = Some(prior.clone());
        prior
    }
}

impl AtMoment for Entry {
    fn at(&self) -> Moment {
        self.sample.at
    }
}

#[derive(Debug)]
pub(crate) struct NavigationFilter {
    entries: TimedWindow<Entry>,
    head: Option<FilterState>,
}

impl Default for NavigationFilter {
    fn default() -> Self {
        Self {
            entries: TimedWindow::new(KEPT, Before::Dropped),
            head: None,
        }
    }
}

impl NavigationFilter {
    pub(crate) const fn head(&self) -> Option<&FilterState> {
        self.head.as_ref()
    }

    pub(crate) fn add_sample(
        &mut self,
        sample: DeviceSample,
        turns: SampleTurns,
        gears: &GearLog,
    ) -> f64 {
        let mut entry = Entry {
            sample,
            turns,
            prior: None,
            measurements: Vec::new(),
        };
        let Some(before) = self.head.take() else {
            self.entries.add(entry, drop);
            return 0.0;
        };
        let prior = entry.propagate_from(&before);
        let growth = prior.motion().forward.abs() - before.motion().forward.abs();
        self.entries.add(entry, drop);
        let newest = self.entries.len() - 1;
        self.head = Some(self.applied_at(newest, prior, None, gears).0);
        growth
    }

    pub(crate) fn mark_hand(&mut self, from: Moment, hand_turn: Option<f64>, gears: &GearLog) {
        let Some(first) = (self.entries.iter()).position(|entry| entry.sample.at >= from) else {
            return;
        };
        for index in first..self.entries.len() {
            if let Some(entry) = self.entries.get_mut(index) {
                entry.turns.hand = hand_turn;
            }
        }
        self.replay_from(first, gears);
    }

    pub(crate) fn add(&mut self, measurement: Measurement, gears: &GearLog) {
        if let Some(attached) = self.attach(measurement) {
            self.replay_from(attached.index, gears);
        }
    }

    pub(crate) fn add_reading(&mut self, reading: Reading, gears: &GearLog) -> Option<Applied> {
        let attached = self.attach(Measurement::Reading(reading))?;
        let prior = self.entries.get(attached.index)?.prior.clone()?;
        let (state, first) = self.applied_at(attached.index, prior, Some(attached.position), gears);
        self.replay_after(attached.index, state, gears);
        first
    }

    fn attach(&mut self, measurement: Measurement) -> Option<Attached> {
        let index = self.entries.index_at_or_before(measurement.at())?;
        let entry = (self.entries.get_mut(index)).filter(|entry| entry.prior.is_some())?;
        let position =
            (entry.measurements).partition_point(|attached| attached.at() <= measurement.at());
        entry.measurements.insert(position, measurement);
        Some(Attached { index, position })
    }

    pub(crate) fn start(&mut self, state: &FilterState, gears: &GearLog) {
        let Some(index) = self.entries.index_at_or_before(state.at) else {
            return;
        };
        for later in index..self.entries.len() {
            if let Some(entry) = self.entries.get_mut(later) {
                entry.prior = (later == index).then(|| FilterState {
                    at: entry.sample.at,
                    ..state.clone()
                });
            }
        }
        self.replay_from(index, gears);
    }

    pub(crate) fn covers(&self, from: Moment) -> bool {
        self.entries
            .first()
            .is_some_and(|first| first.sample.at <= from)
    }

    pub(crate) fn mean_between(&self, from: Moment, to: Moment) -> Option<SampleMean> {
        let inside: Vec<&Entry> = (self.entries.iter())
            .filter(|entry| from <= entry.sample.at && entry.sample.at <= to)
            .collect();
        if inside.len() < 2 {
            return None;
        }
        let count = real(inside.len());
        let sum = |part: fn(&Entry) -> Option<Vector3>| -> Option<Vector3> {
            inside
                .iter()
                .try_fold(Vector3::ZERO, |total, entry| Some(total + part(entry)?))
        };
        Some(SampleMean {
            force: sum(|entry| Some(entry.sample.force))? / count,
            rate: sum(|entry| Some(entry.sample.rate))? / count,
            up: sum(|entry| entry.prior.as_ref().map(|prior| prior.attitude.z))
                .map(|up| up / count),
        })
    }

    fn replay_from(&mut self, index: usize, gears: &GearLog) {
        let Some(prior) = self
            .entries
            .get(index)
            .and_then(|entry| entry.prior.clone())
        else {
            return;
        };
        let state = self.applied_at(index, prior, None, gears).0;
        self.replay_after(index, state, gears);
    }

    fn replay_after(&mut self, index: usize, mut state: FilterState, gears: &GearLog) {
        for later in index + 1..self.entries.len() {
            let Some(entry) = self.entries.get_mut(later) else {
                break;
            };
            let prior = entry.propagate_from(&state);
            state = self.applied_at(later, prior, None, gears).0;
        }
        self.head = Some(state);
    }

    fn applied_at(
        &self,
        index: usize,
        prior: FilterState,
        watched: Option<usize>,
        gears: &GearLog,
    ) -> (FilterState, Option<Applied>) {
        let Some(entry) = self.entries.get(index) else {
            return (prior, None);
        };
        let at = entry.sample.at;
        let mut state = prior;
        let mut first = None;
        for (position, measurement) in entry.measurements.iter().enumerate() {
            if entry.hand_moving() && measurement.ignored_while_hand_moves() {
                continue;
            }
            let applied = measurement.applied_to(&state);
            state = applied.state.clone();
            if watched == Some(position) {
                first = Some(applied);
            }
        }
        let previous = index
            .checked_sub(1)
            .and_then(|previous| self.entries.get(previous))
            .map(|previous| previous.sample.at);
        if state.heading.is_some()
            && !entry.hand_moving()
            && state.motion().forward.abs() > SIDEWAYS_SPEED
            && previous.is_some_and(|previous| period(at) > period(previous))
        {
            state = state.without_sideways_motion();
        }
        if state.heading.is_none()
            && !entry.hand_moving()
            && state.horizontal_speed() > HEADING_SPEED
        {
            state = state.headed_along_travel(gears.travel_at(at));
        }
        (state, first)
    }
}

fn period(at: Moment) -> f64 {
    (at.seconds() / SIDEWAYS_PERIOD.as_secs_f64()).floor()
}

#[cfg(test)]
mod tests;
