// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::VecDeque;

use crate::send_clock::SendTime;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum VehicleValue {
    Change(SendTime),
    Repeat(SendTime),
    Copy,
}

#[derive(Clone, Copy, Debug)]
struct Run {
    speed: f64,
    first: SendTime,
    newest: SendTime,
    changed: bool,
}

const KEPT_RUNS: usize = 16;

#[derive(Debug, Default)]
pub(crate) struct ReadingCadence {
    run: Option<Run>,
    lengths: VecDeque<i32>,
    period: Option<i32>,
}

impl ReadingCadence {
    pub(crate) fn add(&mut self, sent: SendTime, speed: f64) -> VehicleValue {
        let current = match self.run {
            Some(run) if run.speed.total_cmp(&speed).is_eq() => run,
            earlier => {
                if let Some(run) = earlier.filter(|run| run.changed) {
                    self.add_length(sent.count - run.first.count);
                }
                self.run = Some(Run {
                    speed,
                    first: sent,
                    newest: sent,
                    changed: earlier.is_some(),
                });
                return VehicleValue::Change(sent);
            }
        };
        self.run = Some(Run {
            newest: sent,
            ..current
        });
        let Some(per_update) = self.period else {
            return VehicleValue::Copy;
        };
        let overrun = overrun_of(per_update);
        let since_first_repeat = sent.count - current.first.count - per_update - overrun;
        if since_first_repeat < 0 || since_first_repeat % per_update != 0 {
            return VehicleValue::Copy;
        }
        if overrun == 0 {
            return VehicleValue::Repeat(sent);
        }
        if current.newest.count > current.first.count {
            VehicleValue::Repeat(current.newest)
        } else {
            VehicleValue::Copy
        }
    }

    fn add_length(&mut self, length: i32) {
        self.lengths.push_front(length);
        self.lengths.truncate(KEPT_RUNS);
        let lengths = &self.lengths;
        if let Some(shortest) = (lengths.iter().zip(lengths.iter().skip(1)))
            .filter(|(first, second)| first == second)
            .map(|(first, _)| *first)
            .min()
        {
            self.period = Some(shortest);
        }
    }
}

const fn overrun_of(per_update: i32) -> i32 {
    if per_update == 1 { 0 } else { 1 }
}

#[cfg(test)]
mod tests;
