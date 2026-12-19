// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::time::{Duration, Instant};

use librehup_vehicle_data::{
    Arrival, InvalidValue, Sensor, SensorAvailability, SensorValues, Speed, SpeedTrack,
    VehicleMessage,
};

use super::SpeedEstimator;
use crate::device_sample::GRAVITY;
use crate::test_support::Random;
use crate::vector::Vector3;
use crate::{DeviceMotion, FilterRun, Followed, SensorSwitch};

const START: f64 = 3.0;
const TRIP_SECONDS: u32 = 100;
const SAMPLE_RATE: u32 = 100;
const TICK_RATE: u32 = 20;
const KILOMETRES_PER_HOUR: f64 = 3.6;
const SEED: u64 = 11;
const TILT_DEGREES: f64 = 55.0;
const YAW_DEGREES: f64 = 8.0;
const SPEEDOMETER_SCALE: f64 = 1.03;
const FIRST_SEND: f64 = 1.37;
const READING_PERIOD: f64 = 1.0;
const READING_DELAY: f64 = 1.0;
const SHORTEST_WAIT: f64 = 0.004;
const MEAN_WAIT: f64 = 0.015;
const SETTLED: f64 = 5.0;
const LARGEST_ERROR: f64 = 2.0;
const CRUISING: f64 = 40.0;
const HALF_STEP: f64 = 0.5;

#[derive(Clone, Copy, Debug)]
struct Change {
    start: f64,
    duration: f64,
    from: f64,
    to: f64,
}

impl Change {
    const fn kilometres_per_hour(start: f64, duration: f64, from: f64, to: f64) -> Self {
        Self {
            start,
            duration,
            from: from / KILOMETRES_PER_HOUR,
            to: to / KILOMETRES_PER_HOUR,
        }
    }

    fn speed_at(self, time: f64) -> f64 {
        let share = self.share(time);
        self.from + (self.to - self.from) * share * share * (3.0 - 2.0 * share)
    }

    fn acceleration_at(self, time: f64) -> f64 {
        let share = self.share(time);
        if share <= 0.0 || share >= 1.0 {
            0.0
        } else {
            (self.to - self.from) * 6.0 * share * (1.0 - share) / self.duration
        }
    }

    fn share(self, time: f64) -> f64 {
        ((time - self.start) / self.duration).clamp(0.0, 1.0)
    }
}

const CITY: [Change; 4] = [
    Change::kilometres_per_hour(20.0, 8.0, 0.0, 50.0),
    Change::kilometres_per_hour(40.0, 5.0, 50.0, 30.0),
    Change::kilometres_per_hour(55.0, 10.0, 30.0, 80.0),
    Change::kilometres_per_hour(85.0, 8.0, 80.0, 0.0),
];

const CRUISE: [Change; 1] = [Change::kilometres_per_hour(20.0, 10.0, 0.0, 80.0)];

fn speed_at(trip: &[Change], time: f64) -> f64 {
    let current = trip.iter().rev().find(|change| change.start <= time);
    current
        .or(trip.first())
        .map_or(0.0, |change| change.speed_at(time))
}

fn acceleration_at(trip: &[Change], time: f64) -> f64 {
    trip.iter().map(|change| change.acceleration_at(time)).sum()
}

#[derive(Clone, Copy, Debug)]
struct Clock {
    origin: Instant,
}

impl Clock {
    fn new() -> Self {
        Self {
            origin: Instant::now(),
        }
    }

    fn at(self, time: f64) -> Instant {
        self.origin + Duration::from_secs_f64(START + time)
    }

    fn seconds_of(self, at: Instant) -> f64 {
        at.duration_since(self.origin).as_secs_f64() - START
    }
}

fn in_device(vector: Vector3) -> Vector3 {
    let (tilt, yaw) = (TILT_DEGREES.to_radians(), YAW_DEGREES.to_radians());
    let tilted = Vector3::new(
        tilt.cos() * vector.x - tilt.sin() * vector.z,
        vector.y,
        tilt.sin() * vector.x + tilt.cos() * vector.z,
    );
    Vector3::new(
        yaw.cos() * tilted.x + yaw.sin() * tilted.y,
        -yaw.sin() * tilted.x + yaw.cos() * tilted.y,
        tilted.z,
    )
}

#[derive(Clone, Debug)]
enum Event {
    Motion(f64, DeviceMotion),
    Vehicle(f64, Arrival),
    Tick(f64),
}

impl Event {
    const fn time(&self) -> f64 {
        match self {
            Self::Motion(time, _) | Self::Vehicle(time, _) | Self::Tick(time) => *time,
        }
    }
}

fn speed_arrival(at: Instant, meters_per_second: f64) -> Result<Arrival, InvalidValue> {
    Ok(Arrival {
        at,
        message: VehicleMessage::Values(SensorValues::Speed {
            speed: Speed::from_meters_per_second(meters_per_second)?,
            cruise_control: None,
        }),
    })
}

fn events(trip: &[Change], clock: Clock) -> Result<Vec<Event>, InvalidValue> {
    let samples = (0..=TRIP_SECONDS * SAMPLE_RATE).flat_map(|index| {
        let time = f64::from(index) / f64::from(SAMPLE_RATE);
        let force = in_device(Vector3::new(acceleration_at(trip, time), 0.0, GRAVITY));
        let at = clock.at(time);
        [
            Event::Motion(
                time,
                DeviceMotion::SpecificForce {
                    at,
                    x: force.x,
                    y: force.y,
                    z: force.z,
                },
            ),
            Event::Motion(
                time,
                DeviceMotion::TurnRate {
                    at,
                    x: 0.0,
                    y: 0.0,
                    z: 0.0,
                },
            ),
        ]
    });
    let mut random = Random::new(SEED);
    let readings = (0..)
        .map(|count| FIRST_SEND + READING_PERIOD * f64::from(count))
        .take_while(|sent| *sent < f64::from(TRIP_SECONDS))
        .map(|sent| {
            let shown =
                SPEEDOMETER_SCALE * speed_at(trip, sent - READING_DELAY) * KILOMETRES_PER_HOUR;
            let arrival = sent + SHORTEST_WAIT - MEAN_WAIT * (1.0 - random.uniform()).ln();
            Ok(Event::Vehicle(
                arrival,
                speed_arrival(clock.at(arrival), shown.round() / KILOMETRES_PER_HOUR)?,
            ))
        })
        .collect::<Result<Vec<Event>, InvalidValue>>()?;
    let ticks = (0..=TRIP_SECONDS * TICK_RATE)
        .map(|index| Event::Tick(f64::from(index) / f64::from(TICK_RATE)));
    let mut events: Vec<Event> = samples.chain(readings).chain(ticks).collect();
    events.sort_by(|first, second| first.time().total_cmp(&second.time()));
    Ok(events)
}

fn replay(trip: &[Change], clock: Clock) -> Result<Vec<SpeedTrack>, InvalidValue> {
    let mut estimator = SpeedEstimator::new(clock.origin);
    let mut tracks = Vec::new();
    for event in events(trip, clock)? {
        let time = event.time();
        let run = match event {
            Event::Motion(_, motion) => estimator.sense(motion),
            Event::Vehicle(_, arrival) => estimator.follow(&arrival).filter,
            Event::Tick(time) => {
                tracks.extend(estimator.publish(clock.at(time)));
                FilterRun::Continued
            }
        };
        assert_eq!(run, FilterRun::Continued, "at {time}");
    }
    Ok(tracks)
}

fn worst_error(trip: &[Change], tracks: &[SpeedTrack], clock: Clock, from: f64) -> (f64, f64) {
    tracks
        .iter()
        .map(|track| (clock.seconds_of(track.at), track.speed.meters_per_second()))
        .filter(|(time, _)| *time >= from)
        .map(|(time, speed)| {
            (
                time,
                (speed - SPEEDOMETER_SCALE * speed_at(trip, time)).abs() * KILOMETRES_PER_HOUR,
            )
        })
        .max_by(|first, second| first.1.total_cmp(&second.1))
        .unwrap_or((from, f64::INFINITY))
}

#[test]
fn the_published_track_follows_the_speedometer_within_the_largest_error_of_the_design()
-> Result<(), InvalidValue> {
    let clock = Clock::new();
    let tracks = replay(&CITY, clock)?;
    let (worst_time, worst) = worst_error(&CITY, &tracks, clock, SETTLED);

    assert!(worst <= LARGEST_ERROR, "{worst} km/h at {worst_time} s");
    Ok(())
}

#[test]
fn repeated_readings_hold_the_track_of_a_cruise_within_half_a_reading_step()
-> Result<(), InvalidValue> {
    let clock = Clock::new();
    let tracks = replay(&CRUISE, clock)?;
    let (worst_time, worst) = worst_error(&CRUISE, &tracks, clock, CRUISING);

    assert!(worst <= HALF_STEP, "{worst} km/h at {worst_time} s");
    Ok(())
}

#[test]
fn the_first_reading_publishes_a_track_before_any_device_sample() -> Result<(), InvalidValue> {
    let clock = Clock::new();
    let mut estimator = SpeedEstimator::new(clock.origin);

    assert_eq!(estimator.publish(clock.at(FIRST_SEND)), None);
    let followed = estimator.follow(&speed_arrival(
        clock.at(FIRST_SEND),
        50.0 / KILOMETRES_PER_HOUR,
    )?);
    assert_eq!(followed.switch, Some(SensorSwitch::On));
    let track = estimator.publish(clock.at(FIRST_SEND));
    assert!(
        track.is_some_and(|track| track.speed.kilometers_per_hour() > 0.0),
        "{track:?}"
    );
    Ok(())
}

#[test]
fn the_motion_sensors_run_from_a_speed_reading_until_the_speed_sensor_fails()
-> Result<(), InvalidValue> {
    let clock = Clock::new();
    let mut estimator = SpeedEstimator::new(clock.origin);
    let failure = |at, availability| Arrival {
        at,
        message: VehicleMessage::Availability {
            sensor: Sensor::Speed,
            availability,
        },
    };
    let gear = Arrival {
        at: clock.at(0.0),
        message: VehicleMessage::Values(SensorValues::Gear(librehup_vehicle_data::Gear::Drive)),
    };
    let switches: Vec<Option<SensorSwitch>> = [
        gear,
        failure(clock.at(0.5), SensorAvailability::FailedForNow),
        speed_arrival(clock.at(1.0), 10.0)?,
        speed_arrival(clock.at(2.0), 10.0)?,
        failure(clock.at(2.5), SensorAvailability::Available),
        failure(clock.at(3.0), SensorAvailability::FailedForNow),
        failure(clock.at(3.5), SensorAvailability::FailedForGood),
        speed_arrival(clock.at(4.0), 10.0)?,
    ]
    .iter()
    .map(|arrival| estimator.follow(arrival))
    .map(|Followed { switch, .. }| switch)
    .collect();

    assert_eq!(
        switches,
        [
            None,
            None,
            Some(SensorSwitch::On),
            None,
            None,
            Some(SensorSwitch::Off),
            None,
            Some(SensorSwitch::On)
        ]
    );
    Ok(())
}
