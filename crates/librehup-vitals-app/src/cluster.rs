// SPDX-License-Identifier: GPL-3.0-only
use librehup_vehicle_apps::{DistanceUnit, LengthUnit};

use crate::shown::{ShownCruise, ShownFuel, ShownSpeed, ShownVitals};
use crate::units::Figure;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Legend {
    pub gps_speed: Option<ShownSpeed>,
    pub cruise: Option<ShownCruise>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pills {
    pub fuel: Option<FuelPill>,
    pub altitude: Option<Figure<LengthUnit>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FuelPill {
    pub level: Option<ShownFuel>,
    pub range: Option<Figure<DistanceUnit>>,
}

impl ShownVitals {
    #[must_use]
    pub const fn shows_speed_dial(&self) -> bool {
        self.speed.is_some() || self.gps_speed.is_some() || self.cruise.is_some()
    }

    #[must_use]
    pub fn legend(&self) -> Option<Legend> {
        (self.gps_speed.is_some() || self.cruise.is_some()).then_some(Legend {
            gps_speed: self.gps_speed,
            cruise: self.cruise,
        })
    }

    #[must_use]
    pub fn pills(&self) -> Option<Pills> {
        let fuel = (self.fuel.is_some() || self.range.is_some()).then_some(FuelPill {
            level: self.fuel,
            range: self.range,
        });
        (fuel.is_some() || self.altitude.is_some()).then_some(Pills {
            fuel,
            altitude: self.altitude,
        })
    }
}
