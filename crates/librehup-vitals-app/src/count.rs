// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::time::{Duration, Instant};

use librehup_vehicle_apps::SpeedUnit;

use crate::shown::{ShownSpeed, ShownSpeedTrack};
use crate::units::Figure;

const MARGIN: f64 = 0.25;
const NUMBERS_PER_SECOND: u32 = 60;

#[derive(Clone, Copy, Debug)]
struct CountClock {
    counted_at: Instant,
    free_at: Instant,
}

#[derive(Debug, Default)]
pub struct SpeedCount {
    figure: Option<Figure<SpeedUnit>>,
    clock: Option<CountClock>,
}

impl SpeedCount {
    pub fn count(&mut self, speed: Option<ShownSpeed>) -> Option<ShownSpeed> {
        let figure = speed.map(|speed| {
            if let Some(track) = speed.track {
                self.counted_to(track, speed.figure.unit)
            } else {
                self.clock = None;
                speed.figure
            }
        });
        self.figure = figure;
        speed
            .zip(figure)
            .map(|(speed, figure)| ShownSpeed { figure, ..speed })
    }

    fn counted_to(&mut self, track: ShownSpeedTrack, unit: SpeedUnit) -> Figure<SpeedUnit> {
        let period = Duration::from_secs(1) / NUMBERS_PER_SECOND;
        let before = self.figure.filter(|figure| figure.unit == unit);
        let mut figure = before.unwrap_or_else(|| Figure::of(track.speed, unit));
        let mut move_at = (self.clock.filter(|_| before.is_some())).map_or(track.at, |clock| {
            clock.free_at.max(clock.counted_at + period)
        });
        let mut free_at = move_at;
        while move_at <= track.at {
            let Some(next) = next_number(figure.value.get(), track.speed) else {
                break;
            };
            figure = Figure::of(next, unit);
            free_at = move_at + period;
            move_at = free_at;
        }
        self.clock = Some(CountClock {
            counted_at: track.at,
            free_at,
        });
        figure
    }
}

fn next_number(figure: f64, speed: f64) -> Option<f64> {
    let reach = 0.5 + MARGIN;
    if speed > figure + reach {
        Some(figure + 1.0)
    } else if speed < figure - reach {
        Some(figure - 1.0)
    } else {
        None
    }
}

#[cfg(test)]
mod tests;
