// SPDX-License-Identifier: GPL-3.0-only
use std::collections::{BTreeMap, BTreeSet};

use crate::{
    Sensor, SensorAvailability, SensorValues, SpeedTrack, VehicleData, VehicleDataState,
    VehicleReadings,
};

#[derive(Debug, Default)]
pub(crate) struct LatestVehicleData {
    latest: BTreeMap<Sensor, SensorValues>,
    failed: BTreeSet<Sensor>,
    speed_track: Option<SpeedTrack>,
}

impl LatestVehicleData {
    pub(crate) fn record(&mut self, values: SensorValues) {
        let sensor = values.sensor();
        let _had_failed = self.failed.remove(&sensor);
        let _previous = self.latest.insert(sensor, values);
    }

    pub(crate) fn record_availability(
        &mut self,
        sensor: Sensor,
        availability: SensorAvailability,
    ) -> bool {
        match availability {
            SensorAvailability::Available => self.failed.remove(&sensor),
            SensorAvailability::FailedForNow | SensorAvailability::FailedForGood => {
                self.failed.insert(sensor)
            }
        }
    }

    pub(crate) fn record_speed_track(&mut self, track: Option<SpeedTrack>) -> bool {
        let changed = self.speed_track != track;
        self.speed_track = track;
        changed
    }

    pub(crate) fn readings(&self) -> VehicleReadings {
        let daylight = self.working().find_map(|values| match values {
            SensorValues::NightMode(daylight) => Some(*daylight),
            _ => None,
        });
        let vitals = if self.latest.keys().any(|sensor| sensor.reports_vitals()) {
            VehicleDataState::Latest(self.working().fold(VehicleData::default(), with))
        } else {
            VehicleDataState::NothingSent
        };
        let speed_works = (self.working()).any(|values| values.sensor() == Sensor::Speed);
        VehicleReadings {
            daylight,
            vitals,
            speed_track: self.speed_track.filter(|_| speed_works),
        }
    }

    fn working(&self) -> impl Iterator<Item = &SensorValues> {
        (self.latest.iter())
            .filter(|(sensor, _)| !self.failed.contains(sensor))
            .map(|(_, values)| values)
    }
}

fn with(data: VehicleData, values: &SensorValues) -> VehicleData {
    match values {
        SensorValues::NightMode(_) => data,
        SensorValues::Location {
            position,
            altitude,
            gps_speed,
            heading,
        } => VehicleData {
            position: Some(*position),
            altitude: *altitude,
            gps_speed: *gps_speed,
            heading: *heading,
            ..data
        },
        SensorValues::Speed {
            speed,
            cruise_control,
        } => VehicleData {
            speed: Some(*speed),
            cruise_control: *cruise_control,
            ..data
        },
        SensorValues::Fuel { fuel, range } => VehicleData {
            fuel: *fuel,
            range: *range,
            ..data
        },
        SensorValues::ParkingBrake(state) => VehicleData {
            parking_brake: Some(*state),
            ..data
        },
        SensorValues::Gear(gear) => VehicleData {
            gear: Some(*gear),
            ..data
        },
        SensorValues::GpsSatellites {
            in_view,
            used_in_fix,
        } => VehicleData {
            satellites_in_view: Some(*in_view),
            satellites_used_in_fix: Some(*used_in_fix),
            ..data
        },
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::LatestVehicleData;
    use crate::{
        Acceleration, Gear, InvalidValue, ParkingBrakeState, Sensor, SensorAvailability,
        SensorValues, Speed, SpeedTrack, VehicleData, VehicleDataState,
    };

    fn speed(kilometers_per_hour: f64) -> Result<SensorValues, InvalidValue> {
        Ok(SensorValues::Speed {
            speed: Speed::new(kilometers_per_hour)?,
            cruise_control: None,
        })
    }

    #[test]
    fn each_sensor_keeps_its_latest_values() -> Result<(), InvalidValue> {
        let mut latest = LatestVehicleData::default();
        latest.record(speed(50.0)?);
        latest.record(SensorValues::Gear(Gear::Drive));
        latest.record(speed(80.0)?);

        assert_eq!(
            latest.readings().vitals,
            VehicleDataState::Latest(VehicleData {
                speed: Some(Speed::new(80.0)?),
                gear: Some(Gear::Drive),
                ..VehicleData::default()
            })
        );
        Ok(())
    }

    #[test]
    fn a_failed_sensor_hides_only_its_own_values_until_it_works_again() -> Result<(), InvalidValue>
    {
        let mut latest = LatestVehicleData::default();
        latest.record(speed(50.0)?);
        latest.record(SensorValues::ParkingBrake(ParkingBrakeState::Engaged));
        let shown = latest.readings().vitals;

        for failure in [
            SensorAvailability::FailedForNow,
            SensorAvailability::FailedForGood,
        ] {
            assert!(latest.record_availability(Sensor::Speed, failure));
            assert_eq!(
                latest.readings().vitals,
                VehicleDataState::Latest(VehicleData {
                    parking_brake: Some(ParkingBrakeState::Engaged),
                    ..VehicleData::default()
                })
            );
            assert!(latest.record_availability(Sensor::Speed, SensorAvailability::Available));
            assert_eq!(latest.readings().vitals, shown);
        }

        assert!(latest.record_availability(Sensor::Speed, SensorAvailability::FailedForGood));
        latest.record(speed(60.0)?);
        assert_eq!(latest.readings().vitals, shown_with_speed(60.0)?);
        Ok(())
    }

    fn shown_with_speed(kilometers_per_hour: f64) -> Result<VehicleDataState, InvalidValue> {
        Ok(VehicleDataState::Latest(VehicleData {
            speed: Some(Speed::new(kilometers_per_hour)?),
            parking_brake: Some(ParkingBrakeState::Engaged),
            ..VehicleData::default()
        }))
    }

    #[test]
    fn nothing_is_sent_until_a_sensor_sends_its_first_values() -> Result<(), InvalidValue> {
        let mut latest = LatestVehicleData::default();
        assert!(latest.record_availability(Sensor::Speed, SensorAvailability::FailedForNow));
        assert_eq!(latest.readings().vitals, VehicleDataState::NothingSent);

        latest.record(speed(30.0)?);
        assert_eq!(
            latest.readings().vitals,
            VehicleDataState::Latest(VehicleData {
                speed: Some(Speed::new(30.0)?),
                ..VehicleData::default()
            })
        );
        Ok(())
    }

    #[test]
    fn every_sensor_failing_leaves_the_data_empty_but_sent() -> Result<(), InvalidValue> {
        let mut latest = LatestVehicleData::default();
        latest.record(speed(30.0)?);
        assert!(latest.record_availability(Sensor::Speed, SensorAvailability::FailedForNow));

        assert_eq!(
            latest.readings().vitals,
            VehicleDataState::Latest(VehicleData::default())
        );
        Ok(())
    }

    #[test]
    fn the_speed_track_is_shown_only_beside_a_working_speed() -> Result<(), InvalidValue> {
        let track = SpeedTrack {
            at: Instant::now(),
            speed: Speed::new(51.0)?,
            acceleration: Acceleration::from_meters_per_second_squared(0.4)?,
        };
        let mut latest = LatestVehicleData::default();
        latest.record(SensorValues::Gear(Gear::Drive));
        assert!(latest.record_speed_track(Some(track)));
        assert!(!latest.record_speed_track(Some(track)));
        assert_eq!(latest.readings().speed_track, None);

        latest.record(speed(50.0)?);
        assert_eq!(latest.readings().speed_track, Some(track));
        assert!(latest.record_availability(Sensor::Speed, SensorAvailability::FailedForNow));
        assert_eq!(latest.readings().speed_track, None);
        Ok(())
    }
}
