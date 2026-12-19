// SPDX-License-Identifier: GPL-3.0-only
use librehup_vehicle_data::{Position, VehicleData};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CourseFix {
    position: Position,
    bearing: f64,
}

impl CourseFix {
    pub(crate) fn of(data: &VehicleData) -> Option<Self> {
        Some(Self {
            position: data.position?,
            bearing: data.heading?.degrees(),
        })
    }

    #[must_use]
    pub fn curvature_since(self, previous: Self) -> f64 {
        let turn = (self.bearing - previous.bearing + 540.0).rem_euclid(360.0) - 180.0;
        let travelled = previous.position.meters_to(self.position);
        if travelled > 0.0 {
            turn.to_radians() / travelled
        } else {
            0.0
        }
    }
}
