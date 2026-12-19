// SPDX-License-Identifier: GPL-3.0-only
use std::rc::Rc;

use librehup_language::Language;
use librehup_vehicle_apps::{Unit, UnitNames};
use librehup_vitals_app::{
    CompassPoint, CruiseDisplay, CruiseMode, DistanceUnit, Figure, FuelPill, GaugeTile, Indicator,
    LengthUnit, ShownCruise, ShownFuel, ShownGear, ShownHeading, ShownParkingBrake,
    ShownSatellites, SpeedUnit, Whole,
};

use crate::app::VitalsView;
use crate::words::{
    AccuracyNameValues, AccuracyValueValues, AltitudeNameValues, CruiseSetSpeedNameValues,
    FuelAndRangeNameValues, GpsSpeedNameValues, HeadingNameValues, HeadingValueValues,
    LengthValueValues, PositionNameValues, RangeNameValues, RangeValueValues, SatellitesNameValues,
    SatellitesOfValues, SpeedNameValues, Words,
};

#[derive(Clone)]
pub(crate) struct VitalsText {
    pub(crate) words: &'static Words,
    units: Rc<UnitNames>,
}

impl VitalsText {
    pub(crate) fn new(language: Language, units: UnitNames) -> Self {
        Self {
            words: Words::of(language),
            units: Rc::new(units),
        }
    }

    pub(crate) const fn show_view(&self, view: VitalsView) -> &'static str {
        match view {
            VitalsView::Cluster => self.words.show_cluster,
            VitalsView::Gauge => self.words.show_gauge,
        }
    }

    pub(crate) const fn card_switch(&self, on_home: bool) -> &'static str {
        if on_home {
            self.words.remove_from_home
        } else {
            self.words.add_to_home
        }
    }

    pub(crate) const fn tile_label(&self, tile: &GaugeTile) -> &'static str {
        match tile {
            GaugeTile::GpsSpeed(_) => self.words.gps_speed,
            GaugeTile::Cruise(_) => self.words.cruise,
            GaugeTile::ParkingBrake(_) => self.words.parking_brake,
            GaugeTile::Fuel(_) => self.words.fuel,
            GaugeTile::Range(_) => self.words.range,
            GaugeTile::Satellites(_) => self.words.satellites,
        }
    }

    pub(crate) fn tile_name(&self, tile: &GaugeTile) -> String {
        match tile {
            GaugeTile::GpsSpeed(speed) => self.gps_speed_name(speed.figure),
            GaugeTile::Cruise(cruise) => self.cruise_name(*cruise),
            GaugeTile::ParkingBrake(state) => self
                .words
                .parking_brake_name
                .with(self.parking_brake(*state)),
            GaugeTile::Fuel(fuel) => self.fuel_name(*fuel),
            GaugeTile::Range(range) => self.range_name(*range),
            GaugeTile::Satellites(satellites) => {
                self.words.satellites_name.with(SatellitesNameValues {
                    in_use: &satellites.in_use,
                    in_view: &satellites.in_view,
                })
            }
        }
    }

    pub(crate) fn speed_name(&self, speed: Figure<SpeedUnit>) -> String {
        self.words.speed_name.with(SpeedNameValues {
            speed: &speed.value,
            unit: &self.unit(speed.unit),
        })
    }

    pub(crate) fn gps_speed_name(&self, speed: Figure<SpeedUnit>) -> String {
        self.words.gps_speed_name.with(GpsSpeedNameValues {
            speed: &speed.value,
            unit: &self.unit(speed.unit),
        })
    }

    pub(crate) fn cruise_name(&self, cruise: ShownCruise) -> String {
        let mode = self.cruise_mode(cruise.mode);
        match cruise.display() {
            CruiseDisplay::SetSpeed(speed) => {
                self.words
                    .cruise_set_speed_name
                    .with(CruiseSetSpeedNameValues {
                        mode: &mode,
                        speed: &speed.value,
                        unit: &self.unit(speed.unit),
                    })
            }
            CruiseDisplay::State(_) => self.words.cruise_state_name.with(mode),
        }
    }

    pub(crate) fn cruise_value(&self, display: CruiseDisplay) -> String {
        match display {
            CruiseDisplay::SetSpeed(speed) => speed.value.to_string(),
            CruiseDisplay::State(mode) => self.cruise_mode(mode).to_owned(),
        }
    }

    pub(crate) fn cruise_unit(&self, display: CruiseDisplay) -> Option<&str> {
        match display {
            CruiseDisplay::SetSpeed(speed) => Some(self.unit(speed.unit)),
            CruiseDisplay::State(_) => None,
        }
    }

    const fn cruise_mode(&self, mode: CruiseMode) -> &'static str {
        match mode {
            CruiseMode::Holding => self.words.cruise_holding,
            CruiseMode::Standby => self.words.cruise_standby,
            CruiseMode::Off => self.words.cruise_off,
        }
    }

    pub(crate) const fn parking_brake(&self, state: ShownParkingBrake) -> &'static str {
        match state {
            ShownParkingBrake::On => self.words.on,
            ShownParkingBrake::Off => self.words.off,
        }
    }

    pub(crate) fn fuel_name(&self, fuel: ShownFuel) -> String {
        self.words.fuel_name.with(fuel.percent())
    }

    pub(crate) fn range_name(&self, range: Figure<DistanceUnit>) -> String {
        self.words.range_name.with(RangeNameValues {
            range: &range.value,
            unit: &self.unit(range.unit),
        })
    }

    pub(crate) fn fuel_and_range_name(&self, fuel: FuelPill) -> Option<String> {
        match (fuel.level, fuel.range) {
            (Some(level), Some(range)) => {
                Some(self.words.fuel_and_range_name.with(FuelAndRangeNameValues {
                    percent: &level.percent(),
                    range: &range.value,
                    unit: &self.unit(range.unit),
                }))
            }
            (Some(level), None) => Some(self.fuel_name(level)),
            (None, Some(range)) => Some(self.range_name(range)),
            (None, None) => None,
        }
    }

    pub(crate) fn range(&self, range: Figure<DistanceUnit>) -> String {
        self.words.range_value.with(RangeValueValues {
            range: &range.value,
            unit: &self.unit(range.unit),
        })
    }

    pub(crate) fn altitude_name(&self, altitude: Figure<LengthUnit>) -> String {
        self.words.altitude_name.with(AltitudeNameValues {
            altitude: &altitude.value,
            unit: &self.unit(altitude.unit),
        })
    }

    pub(crate) fn length(&self, length: Figure<LengthUnit>) -> String {
        self.words.length_value.with(LengthValueValues {
            length: &length.value,
            unit: &self.unit(length.unit),
        })
    }

    pub(crate) fn accuracy(&self, accuracy: Figure<LengthUnit>) -> String {
        self.words.accuracy_value.with(AccuracyValueValues {
            accuracy: &accuracy.value,
            unit: &self.unit(accuracy.unit),
        })
    }

    pub(crate) fn accuracy_name(&self, accuracy: Figure<LengthUnit>) -> String {
        self.words.accuracy_name.with(AccuracyNameValues {
            accuracy: &accuracy.value,
            unit: &self.unit(accuracy.unit),
        })
    }

    pub(crate) fn coordinate(&self, decimal: &str) -> String {
        self.words.coordinate.with(decimal)
    }

    pub(crate) fn position_name(&self, latitude: &str, longitude: &str) -> String {
        self.words.position_name.with(PositionNameValues {
            latitude: &latitude,
            longitude: &longitude,
        })
    }

    pub(crate) fn degrees(&self, value: Whole) -> String {
        self.words.degrees.with(value)
    }

    pub(crate) fn heading(&self, heading: ShownHeading) -> String {
        self.words.heading_value.with(HeadingValueValues {
            degrees: &heading.degrees,
            point: &self.compass_point(heading.point),
        })
    }

    pub(crate) fn heading_name(&self, heading: ShownHeading) -> String {
        self.words.heading_name.with(HeadingNameValues {
            degrees: &heading.degrees,
            point: &self.compass_point(heading.point),
        })
    }

    pub(crate) fn satellites_of(&self, satellites: ShownSatellites) -> String {
        self.words.satellites_of.with(SatellitesOfValues {
            in_use: &satellites.in_use,
            in_view: &satellites.in_view,
        })
    }

    pub(crate) const fn compass_point(&self, point: CompassPoint) -> &'static str {
        match point {
            CompassPoint::North => self.words.compass_north,
            CompassPoint::NorthEast => self.words.compass_north_east,
            CompassPoint::East => self.words.compass_east,
            CompassPoint::SouthEast => self.words.compass_south_east,
            CompassPoint::South => self.words.compass_south,
            CompassPoint::SouthWest => self.words.compass_south_west,
            CompassPoint::West => self.words.compass_west,
            CompassPoint::NorthWest => self.words.compass_north_west,
        }
    }

    pub(crate) fn gear_mark(&self, gear: ShownGear) -> String {
        match gear {
            ShownGear::Neutral => self.words.gear_mark_neutral.to_owned(),
            ShownGear::Drive => self.words.gear_mark_drive.to_owned(),
            ShownGear::Park => self.words.gear_mark_park.to_owned(),
            ShownGear::Reverse => self.words.gear_mark_reverse.to_owned(),
            ShownGear::Forward(number) => number.to_string(),
        }
    }

    pub(crate) fn indicator_name(&self, indicator: Indicator) -> String {
        match indicator {
            Indicator::Gear(ShownGear::Neutral) => self.words.gear_neutral.to_owned(),
            Indicator::Gear(ShownGear::Drive) => self.words.gear_drive.to_owned(),
            Indicator::Gear(ShownGear::Park) => self.words.gear_park.to_owned(),
            Indicator::Gear(ShownGear::Reverse) => self.words.gear_reverse.to_owned(),
            Indicator::Gear(ShownGear::Forward(number)) => self.words.gear_number.with(number),
            Indicator::ParkingBrake => self.words.parking_brake_on.to_owned(),
        }
    }

    pub(crate) fn unit(&self, unit: impl Into<Unit>) -> &str {
        self.units.name(unit)
    }
}
