// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use num_traits::ToPrimitive;

use crate::numbers::real;
use crate::time::Moment;
use crate::window::{AtMoment, Before, TimedWindow};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SendTime {
    pub at: Moment,
    pub count: i32,
    pub spread: f64,
}

impl SendTime {
    const fn on_clock(at: Moment, count: i32) -> Self {
        Self {
            at,
            count,
            spread: 0.0,
        }
    }

    pub(crate) fn is_off_clock(self) -> bool {
        self.spread > 0.0
    }
}

#[derive(Clone, Copy, Debug)]
struct Arrival {
    at: Moment,
    count: i32,
}

impl AtMoment for Arrival {
    fn at(&self) -> Moment {
        self.at
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Point {
    count: f64,
    time: f64,
}

#[derive(Clone, Copy, Debug)]
struct Line {
    slope: f64,
    intercept: f64,
}

impl Line {
    fn time_at(self, count: f64) -> f64 {
        self.slope * count + self.intercept
    }

    fn through<'a>(points: impl Iterator<Item = &'a Point> + Clone) -> Self {
        let size = real(points.clone().count());
        let mean_count = points.clone().map(|point| point.count).sum::<f64>() / size;
        let mean_time = points.clone().map(|point| point.time).sum::<f64>() / size;
        let slope = points
            .clone()
            .map(|point| (point.count - mean_count) * (point.time - mean_time))
            .sum::<f64>()
            / points
                .map(|point| (point.count - mean_count).powi(2))
                .sum::<f64>();
        Self {
            slope,
            intercept: mean_time - slope * mean_count,
        }
    }

    fn low<'a>(points: impl Iterator<Item = &'a Point> + Clone) -> Self {
        let line = Self::through(points.clone());
        let low = points.filter(move |point| point.time - line.time_at(point.count) < LOW_ARRIVAL);
        if low.clone().count() >= MINIMUM_ARRIVALS {
            Self::through(low)
        } else {
            line
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct SendLine {
    origin: Moment,
    line: Line,
    lowest: f64,
}

impl SendLine {
    fn count_at(self, arrival: Moment) -> Option<i32> {
        let since = arrival - self.origin;
        ((since - self.lowest + LOW_ARRIVAL - self.line.intercept) / self.line.slope)
            .floor()
            .to_i32()
    }
}

const KEPT: Duration = Duration::from_secs(60);
const MINIMUM_ARRIVALS: usize = 6;
const PERIOD_ARRIVALS: usize = 3;
const MINIMUM_PERIOD: f64 = 0.05;
const LOW_ARRIVAL: f64 = 0.05;
const REGULAR_SHARE: f64 = 0.8;
const REGULAR_SPREAD: f64 = 0.25;

#[derive(Debug)]
pub(crate) struct SendClock {
    arrivals: TimedWindow<Arrival>,
    period: Option<f64>,
    send_line: Option<SendLine>,
}

impl Default for SendClock {
    fn default() -> Self {
        Self {
            arrivals: TimedWindow::new(KEPT, Before::Dropped),
            period: None,
            send_line: None,
        }
    }
}

impl SendClock {
    pub(crate) fn sent_at(&mut self, arrival: Moment) -> SendTime {
        let count = self.arrivals.last().map_or(0, |last| {
            let on_line = (self.send_line).and_then(|line| line.count_at(arrival));
            (last.count + 1).max(on_line.unwrap_or_else(|| self.count_after(*last, arrival)))
        });
        self.arrivals.add(Arrival { at: arrival, count }, drop);
        if self.arrivals.len() < MINIMUM_ARRIVALS {
            self.send_line = None;
            if self.arrivals.len() >= PERIOD_ARRIVALS {
                self.period = Some(self.median_period());
            }
            return SendTime::on_clock(arrival, count);
        }
        let Some(origin) = self.arrivals.first().map(|first| first.at) else {
            return SendTime::on_clock(arrival, count);
        };
        let points: Vec<Point> = (self.arrivals.iter())
            .map(|arrival| Point {
                count: f64::from(arrival.count),
                time: arrival.at - origin,
            })
            .collect();
        let first = Line::low(points.iter());
        let early: Vec<bool> = (points.iter())
            .map(|point| point.time - first.time_at(point.count) < -LOW_ARRIVAL)
            .collect();
        let on_time = || {
            (points.iter().zip(&early))
                .filter(|(_, early)| !**early)
                .map(|(point, _)| point)
        };
        let line = if early.contains(&true) {
            Line::low(on_time())
        } else {
            first
        };
        self.period = Some(line.slope);
        let offsets: Vec<f64> = (points.iter())
            .map(|point| point.time - line.time_at(point.count))
            .collect();
        let lowest = (offsets.iter().zip(&early))
            .filter(|(_, early)| !**early)
            .map(|(offset, _)| *offset)
            .fold(f64::INFINITY, f64::min);
        let spreads: Vec<f64> = offsets
            .iter()
            .map(|offset| (offset - lowest).abs())
            .collect();
        let regular =
            percentile(spreads, REGULAR_SHARE).is_some_and(|spread| spread < REGULAR_SPREAD);
        self.send_line = (regular && line.slope > 0.0).then_some(SendLine {
            origin,
            line,
            lowest,
        });
        if !regular {
            SendTime::on_clock(arrival, count)
        } else if early.last() == Some(&true) {
            SendTime {
                at: arrival,
                count,
                spread: line.slope,
            }
        } else {
            SendTime::on_clock(origin + (line.time_at(f64::from(count)) + lowest), count)
        }
    }

    fn count_after(&self, last: Arrival, arrival: Moment) -> i32 {
        let gap = arrival - last.at;
        let between = (self.period)
            .filter(|period| *period > 0.0)
            .unwrap_or(gap.max(MINIMUM_PERIOD));
        last.count + (gap / between).round().to_i32().unwrap_or(0)
    }

    fn median_period(&self) -> f64 {
        let gaps: Vec<f64> = (self.arrivals.iter())
            .zip(self.arrivals.iter().skip(1))
            .map(|(first, second)| {
                (second.at - first.at) / f64::from((second.count - first.count).max(1))
            })
            .collect();
        percentile(gaps, 0.5).unwrap_or(MINIMUM_PERIOD)
    }
}

fn percentile(mut values: Vec<f64>, share: f64) -> Option<f64> {
    values.sort_by(f64::total_cmp);
    let rank = share * real(values.len().checked_sub(1)?);
    let below = rank.floor().to_usize()?;
    let low = *values.get(below)?;
    let high = *values.get(below + 1).or(values.last())?;
    Some(low + (high - low) * (rank - rank.floor()))
}

#[cfg(test)]
mod tests;
