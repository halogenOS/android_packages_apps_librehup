// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use crate::time::Moment;
use crate::window::{Before, Timed, TimedWindow};

const KEPT: Duration = Duration::from_secs(120);
const REACH: Duration = Duration::from_millis(50);
const RATE_SPAN: Duration = Duration::from_millis(400);

#[derive(Debug)]
pub(crate) struct DeviceSpeedRecord {
    points: TimedWindow<Timed<f64>>,
    total: f64,
}

impl Default for DeviceSpeedRecord {
    fn default() -> Self {
        Self {
            points: TimedWindow::new(KEPT, Before::Dropped),
            total: 0.0,
        }
    }
}

impl DeviceSpeedRecord {
    pub(crate) fn add(&mut self, at: Moment, growth: f64) {
        self.total += growth;
        let value = self.total;
        self.points.add(Timed { at, value }, drop);
    }

    pub(crate) fn covers(&self, at: Moment) -> bool {
        self.points.len() > 1
            && self.points.first().is_some_and(|first| first.at <= at)
            && self.points.last().is_some_and(|last| at <= last.at + REACH)
    }

    pub(crate) fn speed_at(&self, at: Moment) -> f64 {
        let Some(index) = self.points.index_at_or_before(at) else {
            return self.points.first().map_or(0.0, |first| first.value);
        };
        let Some(before) = self.points.get(index) else {
            return 0.0;
        };
        self.points.get(index + 1).map_or(before.value, |next| {
            before.value + (next.value - before.value) * ((at - before.at) / (next.at - before.at))
        })
    }

    pub(crate) fn acceleration_at(&self, at: Moment) -> f64 {
        let half = RATE_SPAN / 2;
        (self.speed_at(at + half) - self.speed_at(at - half)) / RATE_SPAN.as_secs_f64()
    }
}
