// SPDX-License-Identifier: GPL-3.0-only
use std::num::NonZeroU8;

use icu_locale_core::locale;
use librehup_vehicle_apps::MeasurementSystem;
use librehup_vehicle_data::{
    Altitude, CruiseControl, CruiseState, Distance, FuelLevel, Gear, Heading, InvalidValue,
    ParkingBrakeState, Position, PositionAccuracy, SatelliteCount, Speed, VehicleData,
};
use librehup_vitals_app::{
    CompassPoint, CoordinateFormat, CourseFix, CruiseDisplay, CruiseMode, DistanceUnit, GaugeTile,
    Indicator, LengthUnit, ShownCruise, ShownGear, ShownVitals, SpeedUnit,
};

type TestResult = Result<(), InvalidValue>;

fn cruising() -> Result<VehicleData, InvalidValue> {
    Ok(VehicleData {
        speed: Some(Speed::new(110.0)?),
        gps_speed: Some(Speed::new(107.0)?),
        gear: NonZeroU8::new(6).map(Gear::Forward),
        parking_brake: Some(ParkingBrakeState::Released),
        cruise_control: Some(CruiseControl {
            state: CruiseState::Holding,
            set_speed: Some(Speed::new(110.0)?),
        }),
        fuel: Some(FuelLevel::new(61.0)?),
        range: Some(Distance::new(402.0)?),
        altitude: Some(Altitude::new(615.0)?),
        heading: Some(Heading::new(202.0)?),
        position: Some(Position::new(
            48.021_55,
            11.347_29,
            Some(PositionAccuracy::new(4.0)?),
        )?),
        satellites_in_view: Some(SatelliteCount::new(16)),
        satellites_used_in_fix: Some(SatelliteCount::new(11)),
    })
}

fn shown(data: &VehicleData, units: MeasurementSystem) -> ShownVitals {
    ShownVitals::of(data, None, units)
}

fn text(value: &impl ToString) -> String {
    value.to_string()
}

#[test]
fn metric_figures_are_whole_numbers_in_metric_units() -> TestResult {
    let shown = shown(&cruising()?, MeasurementSystem::Metric);

    let speed = shown
        .speed
        .map(|speed| (text(&speed.figure.value), speed.figure.unit));
    assert_eq!(speed, Some(("110".into(), SpeedUnit::KilometersPerHour)));
    assert_eq!(
        shown.gps_speed.map(|speed| text(&speed.figure.value)),
        Some("107".into())
    );
    let range = shown.range.map(|range| (text(&range.value), range.unit));
    assert_eq!(range, Some(("402".into(), DistanceUnit::Kilometers)));
    let altitude = shown
        .altitude
        .map(|altitude| (text(&altitude.value), altitude.unit));
    assert_eq!(altitude, Some(("615".into(), LengthUnit::Meters)));
    let fuel = shown.fuel.map(|fuel| (text(&fuel.percent()), fuel.share()));
    assert_eq!(fuel, Some(("61".into(), 0.61)));
    Ok(())
}

#[test]
fn imperial_figures_are_in_miles_and_feet() -> TestResult {
    let shown = shown(&cruising()?, MeasurementSystem::Imperial);

    let speed = shown
        .speed
        .map(|speed| (text(&speed.figure.value), speed.figure.unit));
    assert_eq!(speed, Some(("68".into(), SpeedUnit::MilesPerHour)));
    let set_speed = shown.cruise.and_then(|cruise| cruise.set_speed);
    assert_eq!(set_speed.map(|speed| text(&speed.value)), Some("68".into()));
    let range = shown.range.map(|range| (text(&range.value), range.unit));
    assert_eq!(range, Some(("250".into(), DistanceUnit::Miles)));
    let altitude = shown
        .altitude
        .map(|altitude| (text(&altitude.value), altitude.unit));
    assert_eq!(altitude, Some(("2018".into(), LengthUnit::Feet)));
    let accuracy = shown.position.and_then(|position| position.accuracy);
    assert_eq!(
        accuracy.map(|accuracy| text(&accuracy.value)),
        Some("13".into())
    );
    Ok(())
}

#[test]
fn a_figure_that_rounds_to_zero_has_no_sign() -> TestResult {
    let data = VehicleData {
        altitude: Some(Altitude::new(-0.4)?),
        ..VehicleData::default()
    };
    let shown = shown(&data, MeasurementSystem::Metric);
    assert_eq!(
        shown.altitude.map(|altitude| text(&altitude.value)),
        Some("0".into())
    );
    Ok(())
}

#[test]
fn an_engaged_parking_brake_takes_the_place_of_the_gear() {
    let with = |parking_brake, gear| {
        let data = VehicleData {
            parking_brake,
            gear,
            ..VehicleData::default()
        };
        shown(&data, MeasurementSystem::Metric).indicator
    };

    let engaged = Some(ParkingBrakeState::Engaged);
    let released = Some(ParkingBrakeState::Released);
    assert_eq!(
        with(engaged, Some(Gear::Neutral)),
        Some(Indicator::ParkingBrake)
    );
    assert_eq!(with(engaged, None), Some(Indicator::ParkingBrake));
    assert_eq!(
        with(released, Some(Gear::Reverse)),
        Some(Indicator::Gear(ShownGear::Reverse))
    );
    assert_eq!(
        with(None, Some(Gear::Drive)),
        Some(Indicator::Gear(ShownGear::Drive))
    );
    assert_eq!(with(released, None), None);
}

#[test]
fn cruise_shows_its_set_speed_unless_it_is_off() -> TestResult {
    let set_speed = Some(Speed::new(110.0)?);
    let cruise = |state| {
        let data = VehicleData {
            cruise_control: Some(CruiseControl { state, set_speed }),
            ..VehicleData::default()
        };
        shown(&data, MeasurementSystem::Metric).cruise
    };

    for (state, mode) in [
        (CruiseState::Holding, CruiseMode::Holding),
        (CruiseState::Standby, CruiseMode::Standby),
    ] {
        let on = cruise(state);
        assert_eq!(on.map(|cruise| cruise.mode), Some(mode));
        let value = on.map(|cruise| match cruise.display() {
            CruiseDisplay::SetSpeed(speed) => Some(text(&speed.value)),
            CruiseDisplay::State(_) => None,
        });
        assert_eq!(value, Some(Some("110".into())));
    }
    let off = cruise(CruiseState::Off);
    assert_eq!(
        off,
        Some(ShownCruise {
            mode: CruiseMode::Off,
            set_speed: None,
        })
    );
    assert_eq!(
        off.map(ShownCruise::display),
        Some(CruiseDisplay::State(CruiseMode::Off))
    );
    Ok(())
}

#[test]
fn the_heading_shows_whole_degrees_and_one_of_eight_compass_points() -> TestResult {
    for (bearing, degrees, point) in [
        (22.0, "22", CompassPoint::North),
        (23.0, "23", CompassPoint::NorthEast),
        (202.0, "202", CompassPoint::South),
        (202.6, "203", CompassPoint::SouthWest),
        (337.0, "337", CompassPoint::NorthWest),
        (338.0, "338", CompassPoint::North),
        (359.6, "0", CompassPoint::North),
    ] {
        let data = VehicleData {
            heading: Some(Heading::new(bearing)?),
            ..VehicleData::default()
        };
        let heading = shown(&data, MeasurementSystem::Metric).heading;
        let shown = heading.map(|heading| (text(&heading.degrees), heading.point));
        assert_eq!(shown, Some((degrees.into(), point)), "{bearing}");
    }
    Ok(())
}

#[test]
fn coordinates_show_five_decimals_in_the_format_of_the_locale() -> TestResult {
    let data = VehicleData {
        position: Some(Position::new(48.1, -11.347_294, None)?),
        ..VehicleData::default()
    };
    let Some(position) = shown(&data, MeasurementSystem::Metric).position else {
        panic!("the position is not shown");
    };

    for (locale, latitude, longitude) in [
        (locale!("en"), "48.10000", "-11.34729"),
        (locale!("de"), "48,10000", "-11,34729"),
    ] {
        let Ok(format) = CoordinateFormat::new(&locale) else {
            panic!("the decimal format of {locale} is not loaded");
        };
        assert_eq!(format.format(&position.latitude), latitude);
        assert_eq!(format.format(&position.longitude), longitude);
    }
    Ok(())
}

#[test]
fn gauge_tiles_follow_the_order_of_the_view_and_leave_out_missing_values() -> TestResult {
    let tiles = |data: &VehicleData| {
        let shown = shown(data, MeasurementSystem::Metric);
        shown
            .gauge_tiles()
            .into_iter()
            .map(|tile| match tile {
                GaugeTile::GpsSpeed(_) => "GPS speed",
                GaugeTile::Cruise(_) => "Cruise",
                GaugeTile::ParkingBrake(_) => "Parking brake",
                GaugeTile::Fuel(_) => "Fuel",
                GaugeTile::Range(_) => "Range",
                GaugeTile::Satellites(_) => "Satellites",
            })
            .collect::<Vec<_>>()
    };

    let cruising = cruising()?;
    assert_eq!(
        tiles(&cruising),
        [
            "GPS speed",
            "Cruise",
            "Parking brake",
            "Fuel",
            "Range",
            "Satellites"
        ]
    );
    let missing = VehicleData {
        gps_speed: None,
        parking_brake: None,
        fuel: None,
        cruise_control: None,
        ..cruising
    };
    assert_eq!(tiles(&missing), ["Range", "Satellites"]);
    Ok(())
}

#[test]
fn the_cluster_parts_appear_with_the_values_they_show() -> TestResult {
    let only = |data: VehicleData| shown(&data, MeasurementSystem::Metric);

    let gear_only = only(VehicleData {
        gear: Some(Gear::Drive),
        ..VehicleData::default()
    });
    assert!(!gear_only.shows_speed_dial());
    assert_eq!(gear_only.legend(), None);
    assert_eq!(gear_only.pills(), None);

    let gps_only = only(VehicleData {
        gps_speed: Some(Speed::new(50.0)?),
        ..VehicleData::default()
    });
    assert!(gps_only.shows_speed_dial());
    let legend = gps_only.legend();
    assert!(legend.is_some_and(|legend| legend.gps_speed.is_some() && legend.cruise.is_none()));

    let range_only = only(VehicleData {
        range: Some(Distance::new(300.0)?),
        ..VehicleData::default()
    });
    let pills = range_only.pills().filter(|pills| pills.altitude.is_none());
    let fuel = pills.and_then(|pills| pills.fuel);
    assert!(fuel.is_some_and(|fuel| fuel.range.is_some() && fuel.level.is_none()));
    Ok(())
}

#[test]
fn coordinates_round_half_to_even_on_the_decimals_that_the_vehicle_sends() -> TestResult {
    let Ok(format) = CoordinateFormat::new(&locale!("en")) else {
        panic!("the decimal format of English is not loaded");
    };
    for (e7, shown_degrees) in [
        (480_215_050, "48.02150"),
        (480_215_150, "48.02152"),
        (-113_472_950, "-11.34730"),
    ] {
        let degrees = f64::from(e7) / 1e7;
        let data = VehicleData {
            position: Some(Position::new(degrees, degrees.abs() / 2.0, None)?),
            ..VehicleData::default()
        };
        let Some(position) = shown(&data, MeasurementSystem::Metric).position else {
            panic!("the position is not shown");
        };
        assert_eq!(format.format(&position.latitude), shown_degrees, "{e7}");
    }
    Ok(())
}

#[test]
fn the_course_bends_by_the_turn_over_the_distance_travelled() -> TestResult {
    let fix = |latitude: f64, bearing: f64| -> Result<Option<CourseFix>, InvalidValue> {
        let data = VehicleData {
            position: Some(Position::new(latitude, 11.0, None)?),
            heading: Some(Heading::new(bearing)?),
            ..VehicleData::default()
        };
        Ok(shown(&data, MeasurementSystem::Metric).course)
    };
    let (Some(start), Some(right), Some(left), Some(standing)) = (
        fix(48.0, 350.0)?,
        fix(48.001, 10.0)?,
        fix(48.001, 330.0)?,
        fix(48.0, 10.0)?,
    ) else {
        panic!("a fix with a position and a heading is not shown");
    };
    let travelled = Position::new(48.0, 11.0, None)?.meters_to(Position::new(48.001, 11.0, None)?);

    assert_eq!(
        right.curvature_since(start),
        20_f64.to_radians() / travelled
    );
    assert_eq!(
        left.curvature_since(start),
        -20_f64.to_radians() / travelled
    );
    assert_eq!(standing.curvature_since(start), 0.0);
    Ok(())
}
