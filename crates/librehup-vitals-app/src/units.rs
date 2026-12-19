// SPDX-License-Identifier: GPL-3.0-only
use std::fmt::{self, Display, Formatter};

use librehup_vehicle_apps::{DistanceUnit, LengthUnit, MeasurementSystem, SpeedUnit};
use librehup_vehicle_data::{Acceleration, Altitude, Distance, PositionAccuracy, Speed};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Whole(f64);

impl Whole {
    fn of(value: f64) -> Self {
        Self(value.round() + 0.0)
    }

    #[must_use]
    pub const fn get(self) -> f64 {
        self.0
    }
}

impl Display for Whole {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        write!(formatter, "{:.0}", self.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Figure<U> {
    pub value: Whole,
    pub unit: U,
}

impl<U> Figure<U> {
    pub(crate) fn of(value: f64, unit: U) -> Self {
        Self {
            value: Whole::of(value),
            unit,
        }
    }
}

pub(crate) fn speed_in(unit: SpeedUnit, speed: Speed) -> f64 {
    match unit {
        SpeedUnit::KilometersPerHour => speed.kilometers_per_hour(),
        SpeedUnit::MilesPerHour => speed.miles_per_hour(),
    }
}

pub(crate) fn rate_in(unit: SpeedUnit, acceleration: Acceleration) -> f64 {
    match unit {
        SpeedUnit::KilometersPerHour => acceleration.kilometers_per_hour_per_second(),
        SpeedUnit::MilesPerHour => acceleration.miles_per_hour_per_second(),
    }
}

pub(crate) fn speed(value: Speed, units: MeasurementSystem) -> Figure<SpeedUnit> {
    let unit = SpeedUnit::of(units);
    Figure::of(speed_in(unit, value), unit)
}

pub(crate) fn distance(value: Distance, units: MeasurementSystem) -> Figure<DistanceUnit> {
    match units {
        MeasurementSystem::Metric => Figure::of(value.kilometers(), DistanceUnit::Kilometers),
        MeasurementSystem::Imperial => Figure::of(value.miles(), DistanceUnit::Miles),
    }
}

pub(crate) fn altitude(value: Altitude, units: MeasurementSystem) -> Figure<LengthUnit> {
    match units {
        MeasurementSystem::Metric => Figure::of(value.meters(), LengthUnit::Meters),
        MeasurementSystem::Imperial => Figure::of(value.feet(), LengthUnit::Feet),
    }
}

pub(crate) fn accuracy(value: PositionAccuracy, units: MeasurementSystem) -> Figure<LengthUnit> {
    match units {
        MeasurementSystem::Metric => Figure::of(value.meters(), LengthUnit::Meters),
        MeasurementSystem::Imperial => Figure::of(value.feet(), LengthUnit::Feet),
    }
}

pub(crate) fn percent(value: f64) -> Whole {
    Whole::of(value)
}

pub(crate) fn degrees(value: f64) -> Whole {
    Whole::of(value.round().rem_euclid(360.0))
}
