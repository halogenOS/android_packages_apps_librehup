// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

mod cluster;
mod coordinates;
mod count;
mod course;
mod gauge;
mod shown;
mod units;

pub use cluster::{FuelPill, Legend, Pills};
pub use coordinates::{Coordinate, CoordinateFormat, CoordinateFormatError};
pub use count::SpeedCount;
pub use course::CourseFix;
pub use gauge::GaugeTile;
pub use librehup_vehicle_apps::{DistanceUnit, LengthUnit, SpeedUnit};
pub use shown::{
    CompassPoint, CruiseDisplay, CruiseMode, CruiseTone, Indicator, ShownCruise, ShownFuel,
    ShownGear, ShownHeading, ShownParkingBrake, ShownPosition, ShownSatellites, ShownSpeed,
    ShownSpeedTrack, ShownVitals,
};
pub use units::{Figure, Whole};
