// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use librehup_vehicle_data::Gear;

use crate::time::Moment;
use crate::window::{Before, Timed, TimedWindow};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Travel {
    Forward,
    Backward,
}

impl Travel {
    const fn of(gear: Gear) -> Option<Self> {
        match gear {
            Gear::Drive | Gear::Forward(_) => Some(Self::Forward),
            Gear::Reverse => Some(Self::Backward),
            Gear::Neutral | Gear::Park => None,
        }
    }
}

const KEPT: Duration = Duration::from_secs(10);

#[derive(Debug)]
pub(crate) struct GearLog {
    readings: TimedWindow<Timed<Option<Travel>>>,
}

impl Default for GearLog {
    fn default() -> Self {
        Self {
            readings: TimedWindow::new(KEPT, Before::Kept),
        }
    }
}

impl GearLog {
    pub(crate) fn add(&mut self, at: Moment, gear: Gear) {
        let value = Travel::of(gear);
        self.readings.add(Timed { at, value }, drop);
    }

    pub(crate) fn travel_at(&self, at: Moment) -> Option<Travel> {
        let index = self.readings.index_at_or_before(at)?;
        self.readings.get(index)?.value
    }
}
