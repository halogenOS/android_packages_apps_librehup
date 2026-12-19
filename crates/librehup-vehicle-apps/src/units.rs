// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use crate::MeasurementSystem;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SpeedUnit {
    KilometersPerHour,
    MilesPerHour,
}

impl SpeedUnit {
    #[must_use]
    pub const fn of(units: MeasurementSystem) -> Self {
        match units {
            MeasurementSystem::Metric => Self::KilometersPerHour,
            MeasurementSystem::Imperial => Self::MilesPerHour,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DistanceUnit {
    Kilometers,
    Miles,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LengthUnit {
    Meters,
    Feet,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Unit {
    Speed(SpeedUnit),
    Distance(DistanceUnit),
    Length(LengthUnit),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UnitNames {
    kilometers_per_hour: String,
    miles_per_hour: String,
    kilometers: String,
    miles: String,
    meters: String,
    feet: String,
}

impl UnitNames {
    /// # Errors
    /// Returns the first error that `name` returns for a unit.
    pub fn read<E>(mut name: impl FnMut(Unit) -> Result<String, E>) -> Result<Self, E> {
        Ok(Self {
            kilometers_per_hour: name(Unit::Speed(SpeedUnit::KilometersPerHour))?,
            miles_per_hour: name(Unit::Speed(SpeedUnit::MilesPerHour))?,
            kilometers: name(Unit::Distance(DistanceUnit::Kilometers))?,
            miles: name(Unit::Distance(DistanceUnit::Miles))?,
            meters: name(Unit::Length(LengthUnit::Meters))?,
            feet: name(Unit::Length(LengthUnit::Feet))?,
        })
    }

    #[must_use]
    pub fn name(&self, unit: impl Into<Unit>) -> &str {
        match unit.into() {
            Unit::Speed(SpeedUnit::KilometersPerHour) => &self.kilometers_per_hour,
            Unit::Speed(SpeedUnit::MilesPerHour) => &self.miles_per_hour,
            Unit::Distance(DistanceUnit::Kilometers) => &self.kilometers,
            Unit::Distance(DistanceUnit::Miles) => &self.miles,
            Unit::Length(LengthUnit::Meters) => &self.meters,
            Unit::Length(LengthUnit::Feet) => &self.feet,
        }
    }
}

impl From<SpeedUnit> for Unit {
    fn from(unit: SpeedUnit) -> Self {
        Self::Speed(unit)
    }
}

impl From<DistanceUnit> for Unit {
    fn from(unit: DistanceUnit) -> Self {
        Self::Distance(unit)
    }
}

impl From<LengthUnit> for Unit {
    fn from(unit: LengthUnit) -> Self {
        Self::Length(unit)
    }
}
