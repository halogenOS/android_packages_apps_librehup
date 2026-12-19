// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use crate::time::Moment;
use crate::vector::Vector3;
use crate::window::{AtMoment, Timed};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct DeviceSample {
    pub at: Moment,
    pub force: Vector3,
    pub rate: Vector3,
}

impl AtMoment for DeviceSample {
    fn at(&self) -> Moment {
        self.at
    }
}

pub(crate) const GRAVITY: f64 = 9.806_65;

const FORCE_AGE: Duration = Duration::from_millis(50);

#[derive(Debug, Default)]
pub(crate) struct DeviceSamplePairing {
    force: Option<Timed<Vector3>>,
    previous: Option<Moment>,
}

impl DeviceSamplePairing {
    pub(crate) fn add_force(&mut self, at: Moment, force: Vector3) {
        self.force = Some(Timed { at, value: force });
    }

    pub(crate) fn pair(&mut self, at: Moment, rate: Vector3) -> Option<DeviceSample> {
        let newest = self
            .force
            .filter(|force| at - force.at <= FORCE_AGE.as_secs_f64())?;
        if self.previous.is_some_and(|previous| at <= previous) {
            return None;
        }
        self.previous = Some(at);
        Some(DeviceSample {
            at,
            force: newest.value,
            rate,
        })
    }
}
