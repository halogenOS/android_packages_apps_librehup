// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::time::Instant;

use librehup_vehicle_data::{Acceleration, Speed, SpeedTrack};

use crate::time::Moment;
use crate::window::AtMoment;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Track {
    pub at: Moment,
    pub speed: f64,
    pub acceleration: f64,
}

impl Track {
    pub(crate) fn speed_track(self, origin: Instant) -> Option<SpeedTrack> {
        Some(SpeedTrack {
            at: self.at.instant(origin)?,
            speed: Speed::from_meters_per_second(self.speed).ok()?,
            acceleration: Acceleration::from_meters_per_second_squared(self.acceleration).ok()?,
        })
    }
}

impl AtMoment for Track {
    fn at(&self) -> Moment {
        self.at
    }
}
