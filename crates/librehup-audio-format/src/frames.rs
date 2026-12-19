// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

#[cfg(test)]
mod tests;

const NANOSECONDS_PER_SECOND: u64 = 1_000_000_000;

#[must_use]
pub fn frames_in(duration: Duration, rate: u32) -> u64 {
    let rate = u64::from(rate);
    duration.as_secs() * rate + u64::from(duration.subsec_nanos()) * rate / NANOSECONDS_PER_SECOND
}

#[must_use]
pub fn duration_of(frames: u64, rate: u32) -> Duration {
    let rate = u64::from(rate);
    Duration::from_secs(frames / rate).saturating_add(Duration::from_nanos(
        frames % rate * NANOSECONDS_PER_SECOND / rate,
    ))
}
