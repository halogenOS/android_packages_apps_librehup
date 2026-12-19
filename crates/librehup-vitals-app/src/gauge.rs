// SPDX-License-Identifier: GPL-3.0-only
use librehup_vehicle_apps::DistanceUnit;

use crate::shown::{
    ShownCruise, ShownFuel, ShownParkingBrake, ShownSatellites, ShownSpeed, ShownVitals,
};
use crate::units::Figure;

#[derive(Clone, Debug, PartialEq)]
pub enum GaugeTile {
    GpsSpeed(ShownSpeed),
    Cruise(ShownCruise),
    ParkingBrake(ShownParkingBrake),
    Fuel(ShownFuel),
    Range(Figure<DistanceUnit>),
    Satellites(ShownSatellites),
}

impl ShownVitals {
    #[must_use]
    pub const fn shows_speed_panel(&self) -> bool {
        self.speed.is_some() || self.indicator.is_some()
    }

    #[must_use]
    pub fn gauge_tiles(&self) -> Vec<GaugeTile> {
        [
            self.gps_speed.map(GaugeTile::GpsSpeed),
            self.cruise.map(GaugeTile::Cruise),
            self.parking_brake.map(GaugeTile::ParkingBrake),
            self.fuel.map(GaugeTile::Fuel),
            self.range.map(GaugeTile::Range),
            self.satellites.map(GaugeTile::Satellites),
        ]
        .into_iter()
        .flatten()
        .collect()
    }
}
