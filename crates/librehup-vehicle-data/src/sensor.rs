// SPDX-License-Identifier: GPL-3.0-only
use crate::{
    Altitude, CruiseControl, Daylight, Distance, FuelLevel, Gear, Heading, ParkingBrakeState,
    Position, SatelliteCount, Speed,
};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Sensor {
    NightMode,
    Location,
    Speed,
    Fuel,
    ParkingBrake,
    Gear,
    GpsSatellites,
}

impl Sensor {
    pub(crate) const fn reports_vitals(self) -> bool {
        match self {
            Self::NightMode => false,
            Self::Location
            | Self::Speed
            | Self::Fuel
            | Self::ParkingBrake
            | Self::Gear
            | Self::GpsSatellites => true,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SensorAvailability {
    Available,
    FailedForNow,
    FailedForGood,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SensorValues {
    NightMode(Daylight),
    Location {
        position: Position,
        altitude: Option<Altitude>,
        gps_speed: Option<Speed>,
        heading: Option<Heading>,
    },
    Speed {
        speed: Speed,
        cruise_control: Option<CruiseControl>,
    },
    Fuel {
        fuel: Option<FuelLevel>,
        range: Option<Distance>,
    },
    ParkingBrake(ParkingBrakeState),
    Gear(Gear),
    GpsSatellites {
        in_view: SatelliteCount,
        used_in_fix: SatelliteCount,
    },
}

impl SensorValues {
    #[must_use]
    pub const fn sensor(&self) -> Sensor {
        match self {
            Self::NightMode(_) => Sensor::NightMode,
            Self::Location { .. } => Sensor::Location,
            Self::Speed { .. } => Sensor::Speed,
            Self::Fuel { .. } => Sensor::Fuel,
            Self::ParkingBrake(_) => Sensor::ParkingBrake,
            Self::Gear(_) => Sensor::Gear,
            Self::GpsSatellites { .. } => Sensor::GpsSatellites,
        }
    }
}
