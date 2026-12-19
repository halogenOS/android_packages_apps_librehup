// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::io;
use std::mem::MaybeUninit;
use std::num::TryFromIntError;
use std::time::{Duration, SystemTime, SystemTimeError};

use librehup_settings_core::{TimeOfDay, TimeOfDayError};

const SECONDS_PER_MINUTE: u64 = 60;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ClockReading {
    pub time_of_day: TimeOfDay,
    pub until_next_minute: Duration,
}

/// # Errors
/// Returns an error when the clock or the time zone of the device reports no time of day.
pub fn local_time_of_day() -> Result<TimeOfDay, ClockError> {
    local_clock().map(|reading| reading.time_of_day)
}

/// # Errors
/// Returns an error when the clock or the time zone of the device reports no time of day.
pub fn local_clock() -> Result<ClockReading, ClockError> {
    let since_epoch = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_err(ClockError::BeforeEpoch)?;
    let now = libc::time_t::try_from(since_epoch.as_secs()).map_err(ClockError::Range)?;
    let mut local = MaybeUninit::<libc::tm>::uninit();
    // SAFETY: localtime_r is the foreign function that applies the time zone set on the device,
    // which the standard library does not offer. It reads `now`, which lives across the call,
    // and writes a whole tm into `local`, which is valid for writes of a tm. It uses both
    // pointers only during the call, and it returns null without writing a tm when it fails.
    let converted = unsafe { libc::localtime_r(&raw const now, local.as_mut_ptr()) };
    if converted.is_null() {
        return Err(ClockError::Local(io::Error::last_os_error()));
    }
    // SAFETY: localtime_r returned a pointer to `local`, so it wrote all of `local`.
    let local = unsafe { local.assume_init() };
    let hour = u8::try_from(local.tm_hour).map_err(ClockError::Range)?;
    let minute = u8::try_from(local.tm_min).map_err(ClockError::Range)?;
    let second = u32::try_from(local.tm_sec).map_err(ClockError::Range)?;
    Ok(ClockReading {
        time_of_day: TimeOfDay::new(hour, minute).map_err(ClockError::Time)?,
        until_next_minute: Duration::from_secs(SECONDS_PER_MINUTE)
            .saturating_sub(Duration::new(u64::from(second), since_epoch.subsec_nanos())),
    })
}

#[derive(Debug)]
pub enum ClockError {
    BeforeEpoch(SystemTimeError),
    Range(TryFromIntError),
    Local(io::Error),
    Time(TimeOfDayError),
}

impl Display for ClockError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::BeforeEpoch(_) => "the clock of the device is set before 1970",
            Self::Range(_) => "the clock of the device reported a time out of range",
            Self::Local(_) => "cannot apply the time zone of the device",
            Self::Time(_) => "the clock of the device reported a time of day out of range",
        })
    }
}

impl StdError for ClockError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::BeforeEpoch(error) => Some(error),
            Self::Range(error) => Some(error),
            Self::Local(error) => Some(error),
            Self::Time(error) => Some(error),
        }
    }
}
