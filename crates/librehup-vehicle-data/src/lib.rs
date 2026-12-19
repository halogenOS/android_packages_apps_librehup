// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

mod flow;
mod latest;
mod sensor;

use std::error::Error;
use std::fmt::{Display, Formatter};
use std::num::NonZeroU8;
use std::time::Instant;

pub use flow::{
    Arrival, VehicleDataPublisher, VehicleDataState, VehicleDataSubscriber, VehicleDataWatch,
    VehicleMessage, VehicleReadings, vehicle_data_flow,
};
pub use sensor::{Sensor, SensorAvailability, SensorValues};

const KILOMETERS_PER_MILE: f64 = 1.609_344;
const METERS_PER_FOOT: f64 = 0.3048;
const KILOMETERS_PER_HOUR_IN_METERS_PER_SECOND: f64 = 3.6;
const EARTH_RADIUS: f64 = 6_371_008.8;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct VehicleData {
    pub speed: Option<Speed>,
    pub gps_speed: Option<Speed>,
    pub gear: Option<Gear>,
    pub parking_brake: Option<ParkingBrakeState>,
    pub cruise_control: Option<CruiseControl>,
    pub fuel: Option<FuelLevel>,
    pub range: Option<Distance>,
    pub altitude: Option<Altitude>,
    pub heading: Option<Heading>,
    pub position: Option<Position>,
    pub satellites_in_view: Option<SatelliteCount>,
    pub satellites_used_in_fix: Option<SatelliteCount>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Speed(f64);

impl Speed {
    /// # Errors
    /// Returns an error when the supplied value is invalid.
    pub fn new(kilometers_per_hour: f64) -> Result<Self, InvalidValue> {
        nonnegative(kilometers_per_hour)?;
        Ok(Self(kilometers_per_hour))
    }

    /// # Errors
    /// Returns an error when the supplied value is invalid.
    pub fn from_meters_per_second(meters_per_second: f64) -> Result<Self, InvalidValue> {
        Self::new(meters_per_second * KILOMETERS_PER_HOUR_IN_METERS_PER_SECOND)
    }

    #[must_use]
    pub const fn kilometers_per_hour(self) -> f64 {
        self.0
    }

    #[must_use]
    pub fn meters_per_second(self) -> f64 {
        self.0 / KILOMETERS_PER_HOUR_IN_METERS_PER_SECOND
    }

    #[must_use]
    pub fn miles_per_hour(self) -> f64 {
        self.0 / KILOMETERS_PER_MILE
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Acceleration(f64);

impl Acceleration {
    /// # Errors
    /// Returns an error when the supplied value is invalid.
    pub fn from_meters_per_second_squared(
        meters_per_second_squared: f64,
    ) -> Result<Self, InvalidValue> {
        finite(meters_per_second_squared)?;
        Ok(Self(meters_per_second_squared))
    }

    #[must_use]
    pub const fn meters_per_second_squared(self) -> f64 {
        self.0
    }

    #[must_use]
    pub fn kilometers_per_hour_per_second(self) -> f64 {
        self.0 * KILOMETERS_PER_HOUR_IN_METERS_PER_SECOND
    }

    #[must_use]
    pub fn miles_per_hour_per_second(self) -> f64 {
        self.kilometers_per_hour_per_second() / KILOMETERS_PER_MILE
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpeedTrack {
    pub at: Instant,
    pub speed: Speed,
    pub acceleration: Acceleration,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Distance(f64);

impl Distance {
    /// # Errors
    /// Returns an error when the supplied value is invalid.
    pub fn new(kilometers: f64) -> Result<Self, InvalidValue> {
        nonnegative(kilometers)?;
        Ok(Self(kilometers))
    }

    #[must_use]
    pub const fn kilometers(self) -> f64 {
        self.0
    }

    #[must_use]
    pub fn miles(self) -> f64 {
        self.0 / KILOMETERS_PER_MILE
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Altitude(f64);

impl Altitude {
    /// # Errors
    /// Returns an error when the supplied value is invalid.
    pub fn new(meters: f64) -> Result<Self, InvalidValue> {
        finite(meters)?;
        Ok(Self(meters))
    }

    #[must_use]
    pub const fn meters(self) -> f64 {
        self.0
    }

    #[must_use]
    pub fn feet(self) -> f64 {
        self.0 / METERS_PER_FOOT
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Heading(f64);

impl Heading {
    /// # Errors
    /// Returns an error when the supplied value is invalid.
    pub fn new(degrees: f64) -> Result<Self, InvalidValue> {
        finite(degrees)?;
        Ok(Self(degrees.rem_euclid(360.0)))
    }

    #[must_use]
    pub const fn degrees(self) -> f64 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FuelLevel(f64);

impl FuelLevel {
    /// # Errors
    /// Returns an error when the supplied value is invalid.
    pub fn new(percent: f64) -> Result<Self, InvalidValue> {
        finite(percent)?;
        if (0.0..=100.0).contains(&percent) {
            Ok(Self(percent))
        } else {
            Err(InvalidValue::FuelOutOfRange)
        }
    }

    #[must_use]
    pub const fn percent(self) -> f64 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Daylight {
    Day,
    Night,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Gear {
    Park,
    Reverse,
    Neutral,
    Drive,
    Forward(NonZeroU8),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ParkingBrakeState {
    Released,
    Engaged,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CruiseState {
    Off,
    Standby,
    Holding,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CruiseControl {
    pub state: CruiseState,
    pub set_speed: Option<Speed>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SatelliteCount(u32);

impl SatelliteCount {
    #[must_use]
    pub const fn new(count: u32) -> Self {
        Self(count)
    }

    #[must_use]
    pub const fn count(self) -> u32 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PositionAccuracy(f64);

impl PositionAccuracy {
    /// # Errors
    /// Returns an error when the supplied value is invalid.
    pub fn new(meters: f64) -> Result<Self, InvalidValue> {
        nonnegative(meters)?;
        Ok(Self(meters))
    }

    #[must_use]
    pub const fn meters(self) -> f64 {
        self.0
    }

    #[must_use]
    pub fn feet(self) -> f64 {
        self.0 / METERS_PER_FOOT
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Position {
    latitude: f64,
    longitude: f64,
    accuracy: Option<PositionAccuracy>,
}

impl Position {
    /// # Errors
    /// Returns an error when the supplied coordinates are invalid.
    pub fn new(
        latitude: f64,
        longitude: f64,
        accuracy: Option<PositionAccuracy>,
    ) -> Result<Self, InvalidValue> {
        if !latitude.is_finite() || !(-90.0..=90.0).contains(&latitude) {
            return Err(InvalidValue::InvalidLatitude);
        }
        if !longitude.is_finite() || !(-180.0..=180.0).contains(&longitude) {
            return Err(InvalidValue::InvalidLongitude);
        }
        Ok(Self {
            latitude,
            longitude,
            accuracy,
        })
    }

    #[must_use]
    pub const fn latitude(self) -> f64 {
        self.latitude
    }

    #[must_use]
    pub const fn longitude(self) -> f64 {
        self.longitude
    }

    #[must_use]
    pub const fn accuracy(self) -> Option<PositionAccuracy> {
        self.accuracy
    }

    #[must_use]
    pub fn meters_to(self, other: Self) -> f64 {
        let (from, to) = (self.latitude.to_radians(), other.latitude.to_radians());
        let half_north = (to - from) / 2.0;
        let half_east = (other.longitude - self.longitude).to_radians() / 2.0;
        let haversine = half_north.sin().powi(2) + from.cos() * to.cos() * half_east.sin().powi(2);
        2.0 * EARTH_RADIUS * haversine.sqrt().asin()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InvalidValue {
    NotFinite,
    Negative,
    FuelOutOfRange,
    InvalidLatitude,
    InvalidLongitude,
}

impl Display for InvalidValue {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::NotFinite => "the value must be finite",
            Self::Negative => "the value must not be negative",
            Self::FuelOutOfRange => "the fuel level must be between 0 and 100 percent",
            Self::InvalidLatitude => "the latitude must be between -90 and 90 degrees",
            Self::InvalidLongitude => "the longitude must be between -180 and 180 degrees",
        })
    }
}

impl Error for InvalidValue {}

fn finite(value: f64) -> Result<(), InvalidValue> {
    if value.is_finite() {
        Ok(())
    } else {
        Err(InvalidValue::NotFinite)
    }
}

fn nonnegative(value: f64) -> Result<(), InvalidValue> {
    finite(value)?;
    if value >= 0.0 {
        Ok(())
    } else {
        Err(InvalidValue::Negative)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Acceleration, Altitude, Distance, FuelLevel, Heading, InvalidValue, Position,
        PositionAccuracy, Speed, VehicleData,
    };

    #[test]
    fn vehicle_data_defaults_to_unavailable() {
        let data = VehicleData::default();
        assert!(data.speed.is_none());
        assert!(data.gps_speed.is_none());
        assert!(data.gear.is_none());
        assert!(data.parking_brake.is_none());
        assert!(data.cruise_control.is_none());
        assert!(data.fuel.is_none());
        assert!(data.range.is_none());
        assert!(data.altitude.is_none());
        assert!(data.heading.is_none());
        assert!(data.position.is_none());
        assert!(data.satellites_in_view.is_none());
        assert!(data.satellites_used_in_fix.is_none());
    }

    #[test]
    fn canonical_values_reject_invalid_numbers() {
        assert_eq!(Speed::new(-1.0), Err(InvalidValue::Negative));
        assert_eq!(Distance::new(f64::NAN), Err(InvalidValue::NotFinite));
        assert_eq!(Altitude::new(f64::INFINITY), Err(InvalidValue::NotFinite));
        assert_eq!(FuelLevel::new(101.0), Err(InvalidValue::FuelOutOfRange));
        assert_eq!(PositionAccuracy::new(-1.0), Err(InvalidValue::Negative));
        assert_eq!(
            Acceleration::from_meters_per_second_squared(f64::NAN),
            Err(InvalidValue::NotFinite)
        );
    }

    #[test]
    fn quantities_convert_into_the_units_of_both_measurement_systems() -> Result<(), InvalidValue> {
        let speed = Speed::from_meters_per_second(10.0)?;
        assert!((speed.kilometers_per_hour() - 36.0).abs() < 1e-9);
        assert!((speed.meters_per_second() - 10.0).abs() < 1e-9);
        assert!((Speed::new(160.934_4)?.miles_per_hour() - 100.0).abs() < 1e-9);
        assert!((Distance::new(1.609_344)?.miles() - 1.0).abs() < 1e-9);
        assert!((Altitude::new(0.3048)?.feet() - 1.0).abs() < 1e-9);
        assert!((PositionAccuracy::new(3.048)?.feet() - 10.0).abs() < 1e-9);
        let braking = Acceleration::from_meters_per_second_squared(-10.0)?;
        assert!((braking.kilometers_per_hour_per_second() + 36.0).abs() < 1e-9);
        assert!((braking.miles_per_hour_per_second() + 36.0 / 1.609_344).abs() < 1e-9);
        Ok(())
    }

    #[test]
    fn headings_are_normalized() -> Result<(), InvalidValue> {
        assert_eq!(
            Heading::new(-158.0)?.degrees().to_bits(),
            202.0_f64.to_bits()
        );
        Ok(())
    }

    #[test]
    fn positions_validate_coordinates() -> Result<(), InvalidValue> {
        let accuracy = PositionAccuracy::new(8.0)?;
        assert_eq!(
            Position::new(91.0, 11.58, Some(accuracy)),
            Err(InvalidValue::InvalidLatitude)
        );
        assert_eq!(
            Position::new(48.14, -181.0, Some(accuracy)),
            Err(InvalidValue::InvalidLongitude)
        );
        Ok(())
    }

    #[test]
    fn valid_coordinates_do_not_require_accuracy() -> Result<(), InvalidValue> {
        let position = Position::new(48.14, 11.58, None)?;

        assert_eq!(position.latitude().to_bits(), 48.14_f64.to_bits());
        assert_eq!(position.longitude().to_bits(), 11.58_f64.to_bits());
        assert_eq!(position.accuracy(), None);
        Ok(())
    }

    #[test]
    fn the_distance_between_positions_follows_the_surface_of_the_earth() -> Result<(), InvalidValue>
    {
        let equator = Position::new(0.0, 0.0, None)?;
        let degree_east = Position::new(0.0, 1.0, None)?;
        let quarter_turn = std::f64::consts::FRAC_PI_2 * super::EARTH_RADIUS;

        assert!((equator.meters_to(degree_east) - quarter_turn / 90.0).abs() < 1e-6);
        assert_eq!(
            degree_east.meters_to(degree_east).to_bits(),
            0.0_f64.to_bits()
        );
        Ok(())
    }
}
