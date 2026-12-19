// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::cell::RefCell;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

use super::{ClockReading, SensorClock};

fn start() -> Instant {
    Instant::now() + Duration::from_secs(60)
}

fn millis(count: u64) -> Duration {
    Duration::from_millis(count)
}

fn reading(start: Instant, before: u64, boot: u64, after: u64) -> ClockReading {
    ClockReading {
        before: start + millis(before),
        boot: millis(boot),
        after: start + millis(after),
    }
}

#[test]
fn a_timestamp_takes_the_offset_at_the_middle_of_the_reading() {
    let start = start();
    let mut readings = VecDeque::from(vec![reading(start, 100, 5_000, 104); 8]);
    let mut clock = SensorClock::new(|| readings.pop_front());

    let mut instant_at = |boot| {
        clock
            .as_mut()
            .and_then(|clock| clock.instant_at(millis(boot)))
    };
    assert_eq!(instant_at(5_500), Some(start + millis(602)));
    assert_eq!(instant_at(4_000), start.checked_sub(millis(898)));
}

#[test]
fn the_reading_with_the_shortest_gap_measures_the_offset() {
    let start = start();
    let mut readings = VecDeque::from(vec![
        reading(start, 0, 1_000, 20),
        reading(start, 30, 1_032, 34),
        reading(start, 40, 1_050, 60),
        reading(start, 70, 1_075, 74),
        reading(start, 80, 1_090, 100),
        reading(start, 110, 1_120, 130),
        reading(start, 140, 1_150, 160),
        reading(start, 170, 1_180, 190),
    ]);
    let clock = SensorClock::new(|| readings.pop_front());

    assert_eq!(
        clock.and_then(|mut clock| clock.instant_at(millis(1_032))),
        Some(start + millis(32))
    );
}

#[test]
fn a_clock_that_cannot_be_read_converts_nothing() {
    let start = start();
    let mut reads = 0;
    let mut clock = SensorClock::new(|| {
        reads += 1;
        (reads <= 8).then(|| reading(start, 0, 0, 0))
    });

    assert_eq!(
        clock
            .as_mut()
            .and_then(|clock| clock.instant_at(millis(9_999))),
        Some(start + millis(9_999))
    );
    assert_eq!(
        clock.and_then(|mut clock| clock.instant_at(millis(10_000))),
        None
    );
}

#[test]
fn the_offset_is_measured_again_after_ten_seconds_of_sensor_time() {
    let start = start();
    let reads = RefCell::new(0_u64);
    let mut clock = SensorClock::new(|| {
        let mut count = reads.borrow_mut();
        *count += 1;
        let drift = if *count > 8 { 3 } else { 0 };
        Some(reading(start, 1_000, 1_000 - drift, 1_000))
    });

    let mut instant_at = |boot| {
        clock
            .as_mut()
            .and_then(|clock| clock.instant_at(millis(boot)))
    };
    assert_eq!(instant_at(10_999), Some(start + millis(10_999)));
    assert_eq!(*reads.borrow(), 8);
    assert_eq!(instant_at(11_000), Some(start + millis(11_003)));
    assert_eq!(*reads.borrow(), 16);
}
