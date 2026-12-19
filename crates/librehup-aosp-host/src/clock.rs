// SPDX-License-Identifier: GPL-3.0-only
use std::num::TryFromIntError;
use std::time::Duration;

use rustix::time::{ClockId, clock_gettime};

/// # Errors
/// Returns an error for a time before the start of the clock.
pub fn boot_time_now() -> Result<Duration, TryFromIntError> {
    Duration::try_from(clock_gettime(ClockId::Boottime))
}

/// # Errors
/// Returns an error for a time before the start of the clock.
pub fn monotonic_now() -> Result<Duration, TryFromIntError> {
    Duration::try_from(clock_gettime(ClockId::Monotonic))
}
