// SPDX-License-Identifier: GPL-3.0-only
use std::num::NonZeroU8;
use std::time::Instant;

use librehup_vehicle_apps::{DistanceUnit, LengthUnit, MeasurementSystem, SpeedUnit};
use librehup_vehicle_data::{
    CruiseControl, CruiseState, FuelLevel, Gear, Heading, ParkingBrakeState, Position, Speed,
    SpeedTrack, VehicleData,
};

use crate::coordinates::Coordinate;
use crate::course::CourseFix;
use crate::units::{self, Figure, Whole};

#[derive(Clone, Debug, PartialEq)]
pub struct ShownVitals {
    pub speed: Option<ShownSpeed>,
    pub gps_speed: Option<ShownSpeed>,
    pub cruise: Option<ShownCruise>,
    pub indicator: Option<Indicator>,
    pub parking_brake: Option<ShownParkingBrake>,
    pub fuel: Option<ShownFuel>,
    pub range: Option<Figure<DistanceUnit>>,
    pub altitude: Option<Figure<LengthUnit>>,
    pub heading: Option<ShownHeading>,
    pub position: Option<ShownPosition>,
    pub course: Option<CourseFix>,
    pub satellites: Option<ShownSatellites>,
}

impl ShownVitals {
    #[must_use]
    pub fn of(
        data: &VehicleData,
        speed_track: Option<SpeedTrack>,
        units: MeasurementSystem,
    ) -> Self {
        let speed = |speed, track| ShownSpeed::of(speed, track, units);
        Self {
            speed: data.speed.map(|reading| speed(reading, speed_track)),
            gps_speed: data.gps_speed.map(|gps| speed(gps, None)),
            cruise: (data.cruise_control).map(|cruise| ShownCruise::of(cruise, units)),
            indicator: Indicator::of(data),
            parking_brake: data.parking_brake.map(ShownParkingBrake::of),
            fuel: data.fuel.map(ShownFuel),
            range: data.range.map(|range| units::distance(range, units)),
            altitude: (data.altitude).map(|altitude| units::altitude(altitude, units)),
            heading: data.heading.map(ShownHeading::of),
            position: (data.position).and_then(|position| ShownPosition::of(position, units)),
            course: CourseFix::of(data),
            satellites: ShownSatellites::of(data),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShownSpeed {
    pub figure: Figure<SpeedUnit>,
    pub meters_per_second: f64,
    pub track: Option<ShownSpeedTrack>,
}

impl ShownSpeed {
    fn of(speed: Speed, track: Option<SpeedTrack>, units: MeasurementSystem) -> Self {
        let figure = units::speed(speed, units);
        Self {
            figure,
            meters_per_second: speed.meters_per_second(),
            track: track.map(|track| ShownSpeedTrack::of(track, figure.unit)),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShownSpeedTrack {
    pub at: Instant,
    pub speed: f64,
    pub rate: f64,
    pub acceleration: f64,
}

impl ShownSpeedTrack {
    fn of(track: SpeedTrack, unit: SpeedUnit) -> Self {
        Self {
            at: track.at,
            speed: units::speed_in(unit, track.speed),
            rate: units::rate_in(unit, track.acceleration),
            acceleration: track.acceleration.meters_per_second_squared(),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CruiseMode {
    Holding,
    Standby,
    Off,
}

impl CruiseMode {
    const fn of(state: CruiseState) -> Self {
        match state {
            CruiseState::Holding => Self::Holding,
            CruiseState::Standby => Self::Standby,
            CruiseState::Off => Self::Off,
        }
    }

    #[must_use]
    pub const fn tone(self) -> CruiseTone {
        match self {
            Self::Holding => CruiseTone::Accent,
            Self::Standby => CruiseTone::Muted,
            Self::Off => CruiseTone::Plain,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CruiseTone {
    Accent,
    Muted,
    Plain,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShownCruise {
    pub mode: CruiseMode,
    pub set_speed: Option<Figure<SpeedUnit>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CruiseDisplay {
    SetSpeed(Figure<SpeedUnit>),
    State(CruiseMode),
}

impl ShownCruise {
    fn of(cruise: CruiseControl, units: MeasurementSystem) -> Self {
        let mode = CruiseMode::of(cruise.state);
        Self {
            mode,
            set_speed: (cruise.set_speed)
                .filter(|_| mode != CruiseMode::Off)
                .map(|speed| units::speed(speed, units)),
        }
    }

    #[must_use]
    pub fn display(self) -> CruiseDisplay {
        self.set_speed
            .map_or(CruiseDisplay::State(self.mode), CruiseDisplay::SetSpeed)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ShownGear {
    Park,
    Reverse,
    Neutral,
    Drive,
    Forward(NonZeroU8),
}

impl ShownGear {
    const fn of(gear: Gear) -> Self {
        match gear {
            Gear::Park => Self::Park,
            Gear::Reverse => Self::Reverse,
            Gear::Neutral => Self::Neutral,
            Gear::Drive => Self::Drive,
            Gear::Forward(number) => Self::Forward(number),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Indicator {
    Gear(ShownGear),
    ParkingBrake,
}

impl Indicator {
    fn of(data: &VehicleData) -> Option<Self> {
        match (data.parking_brake, data.gear) {
            (Some(ParkingBrakeState::Engaged), _) => Some(Self::ParkingBrake),
            (_, gear) => gear.map(|gear| Self::Gear(ShownGear::of(gear))),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ShownParkingBrake {
    On,
    Off,
}

impl ShownParkingBrake {
    const fn of(state: ParkingBrakeState) -> Self {
        match state {
            ParkingBrakeState::Engaged => Self::On,
            ParkingBrakeState::Released => Self::Off,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShownFuel(FuelLevel);

impl ShownFuel {
    #[must_use]
    pub fn percent(self) -> Whole {
        units::percent(self.0.percent())
    }

    #[must_use]
    pub fn share(self) -> f64 {
        self.0.percent() / 100.0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CompassPoint {
    North,
    NorthEast,
    East,
    SouthEast,
    South,
    SouthWest,
    West,
    NorthWest,
}

const SECTORS: [(CompassPoint, f64); 8] = [
    (CompassPoint::North, 22.5),
    (CompassPoint::NorthEast, 67.5),
    (CompassPoint::East, 112.5),
    (CompassPoint::SouthEast, 157.5),
    (CompassPoint::South, 202.5),
    (CompassPoint::SouthWest, 247.5),
    (CompassPoint::West, 292.5),
    (CompassPoint::NorthWest, 337.5),
];

impl CompassPoint {
    #[must_use]
    pub fn of(degrees: f64) -> Self {
        (SECTORS.into_iter())
            .find(|&(_, end)| degrees < end)
            .map_or(Self::North, |(point, _)| point)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShownHeading {
    pub degrees: Whole,
    pub point: CompassPoint,
}

impl ShownHeading {
    fn of(heading: Heading) -> Self {
        let degrees = units::degrees(heading.degrees());
        Self {
            degrees,
            point: CompassPoint::of(degrees.get()),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShownPosition {
    pub latitude: Coordinate,
    pub longitude: Coordinate,
    pub accuracy: Option<Figure<LengthUnit>>,
}

impl ShownPosition {
    fn of(position: Position, units: MeasurementSystem) -> Option<Self> {
        Some(Self {
            latitude: Coordinate::of(position.latitude())?,
            longitude: Coordinate::of(position.longitude())?,
            accuracy: (position.accuracy()).map(|accuracy| units::accuracy(accuracy, units)),
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ShownSatellites {
    pub in_use: u32,
    pub in_view: u32,
}

impl ShownSatellites {
    fn of(data: &VehicleData) -> Option<Self> {
        Some(Self {
            in_use: data.satellites_used_in_fix?.count(),
            in_view: data.satellites_in_view?.count(),
        })
    }
}
