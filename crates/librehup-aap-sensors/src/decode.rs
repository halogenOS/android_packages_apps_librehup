// SPDX-License-Identifier: GPL-3.0-only
use std::num::NonZeroU8;

use librehup_vehicle_data::{
    Altitude, CruiseControl, CruiseState, Daylight, Distance, FuelLevel, Gear, Heading,
    ParkingBrakeState, Position, PositionAccuracy, SatelliteCount, Sensor, SensorValues, Speed,
};
use prost::{DecodeError, Message};

use crate::wire::{
    FuelBatch, FuelData, GearBatch, GearData, GpsSatelliteBatch, GpsSatelliteData, LocationBatch,
    NightModeBatch, NightModeData, ParkingBrakeBatch, ParkingBrakeData, SpeedBatch, SpeedData,
};

pub(crate) fn decode_batch(
    sensor: Sensor,
    body: &[u8],
) -> Result<Option<SensorValues>, DecodeError> {
    match sensor {
        Sensor::NightMode => decode::<NightModeBatch>(body, night_mode),
        Sensor::Location => decode::<LocationBatch>(body, location),
        Sensor::Speed => decode::<SpeedBatch>(body, speed),
        Sensor::Fuel => decode::<FuelBatch>(body, fuel),
        Sensor::ParkingBrake => decode::<ParkingBrakeBatch>(body, parking_brake),
        Sensor::Gear => decode::<GearBatch>(body, gear),
        Sensor::GpsSatellites => decode::<GpsSatelliteBatch>(body, satellites),
    }
}

fn decode<B>(
    body: &[u8],
    read: fn(&B) -> Option<SensorValues>,
) -> Result<Option<SensorValues>, DecodeError>
where
    B: Message + Default,
{
    Ok(read(&B::decode(body)?))
}

fn last<T>(values: &[T], convert: impl Fn(&T) -> Option<SensorValues>) -> Option<SensorValues> {
    values.iter().rev().find_map(convert)
}

fn scaled(value: i32, per_unit: f64) -> f64 {
    f64::from(value) / per_unit
}

fn speed_from_metres_per_second(value: i32) -> Option<Speed> {
    Speed::from_meters_per_second(scaled(value, 1e3)).ok()
}

fn night_mode(batch: &NightModeBatch) -> Option<SensorValues> {
    last(&batch.values, |data: &NightModeData| {
        let daylight = if data.night_mode? {
            Daylight::Night
        } else {
            Daylight::Day
        };
        Some(SensorValues::NightMode(daylight))
    })
}

fn location(batch: &LocationBatch) -> Option<SensorValues> {
    last(&batch.values, |data| {
        let accuracy = data
            .accuracy_e3
            .and_then(|value| PositionAccuracy::new(f64::from(value) / 1e3).ok());
        let position = Position::new(
            scaled(data.latitude_e7?, 1e7),
            scaled(data.longitude_e7?, 1e7),
            accuracy,
        )
        .ok()?;
        Some(SensorValues::Location {
            position,
            altitude: data
                .altitude_e2
                .and_then(|value| Altitude::new(scaled(value, 1e2)).ok()),
            gps_speed: data.speed_e3.and_then(speed_from_metres_per_second),
            heading: data
                .bearing_e6
                .and_then(|value| Heading::new(scaled(value, 1e6)).ok()),
        })
    })
}

fn cruise(data: &SpeedData) -> Option<CruiseControl> {
    let set_speed = data
        .cruise_set_speed
        .and_then(speed_from_metres_per_second)
        .filter(|speed| speed.kilometers_per_hour() > 0.0);
    let state = match (data.cruise_engaged, set_speed) {
        (Some(true), _) => CruiseState::Holding,
        (_, Some(_)) => CruiseState::Standby,
        (Some(false), None) => CruiseState::Off,
        (None, None) if data.cruise_set_speed.is_some() => CruiseState::Off,
        (None, None) => return None,
    };
    Some(CruiseControl { state, set_speed })
}

fn speed(batch: &SpeedBatch) -> Option<SensorValues> {
    last(&batch.values, |data| {
        Some(SensorValues::Speed {
            speed: speed_from_metres_per_second(data.speed_e3?)?,
            cruise_control: cruise(data),
        })
    })
}

fn fuel(batch: &FuelBatch) -> Option<SensorValues> {
    last(&batch.values, |data: &FuelData| {
        let fuel = data
            .fuel_level
            .and_then(|value| FuelLevel::new(f64::from(value)).ok());
        let range = data
            .range
            .and_then(|value| Distance::new(f64::from(value)).ok());
        (fuel.is_some() || range.is_some()).then_some(SensorValues::Fuel { fuel, range })
    })
}

fn parking_brake(batch: &ParkingBrakeBatch) -> Option<SensorValues> {
    last(&batch.values, |data: &ParkingBrakeData| {
        let state = if data.parking_brake? {
            ParkingBrakeState::Engaged
        } else {
            ParkingBrakeState::Released
        };
        Some(SensorValues::ParkingBrake(state))
    })
}

fn gear(batch: &GearBatch) -> Option<SensorValues> {
    last(&batch.values, |data: &GearData| {
        let gear = match data.gear? {
            0 => Gear::Neutral,
            1..=10 => Gear::Forward(u8::try_from(data.gear?).ok().and_then(NonZeroU8::new)?),
            100 => Gear::Drive,
            101 => Gear::Park,
            102 => Gear::Reverse,
            _ => return None,
        };
        Some(SensorValues::Gear(gear))
    })
}

fn satellites(batch: &GpsSatelliteBatch) -> Option<SensorValues> {
    last(&batch.values, |data: &GpsSatelliteData| {
        let first = u32::try_from(data.first_count?).ok()?;
        let second = u32::try_from(data.second_count?).ok()?;
        Some(SensorValues::GpsSatellites {
            in_view: SatelliteCount::new(first.max(second)),
            used_in_fix: SatelliteCount::new(first.min(second)),
        })
    })
}
