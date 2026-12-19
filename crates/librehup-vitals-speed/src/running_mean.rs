// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use crate::numbers::real;
use crate::time::Moment;
use crate::vector::Vector3;
use crate::window::{Before, Timed, TimedWindow};

#[derive(Debug)]
pub(crate) struct RunningMean {
    values: TimedWindow<Timed<Vector3>>,
    total: Vector3,
}

impl RunningMean {
    pub(crate) const fn new(span: Duration) -> Self {
        Self {
            values: TimedWindow::new(span, Before::Dropped),
            total: Vector3::ZERO,
        }
    }

    pub(crate) fn count(&self) -> usize {
        self.values.len()
    }

    pub(crate) fn mean(&self) -> Vector3 {
        self.total / real(self.values.len())
    }

    pub(crate) fn add(&mut self, at: Moment, value: Vector3) {
        self.total += value;
        let total = &mut self.total;
        self.values
            .add(Timed { at, value }, |gone| *total -= gone.value);
    }
}
