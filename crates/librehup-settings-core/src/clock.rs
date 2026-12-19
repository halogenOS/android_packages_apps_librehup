// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error;
use std::fmt::{Display, Formatter};

const HOURS_PER_DAY: u8 = 24;
const MINUTES_PER_HOUR: u8 = 60;
const HOURS_PER_HALF_DAY: u8 = 12;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TimeOfDay {
    hour: u8,
    minute: u8,
}

impl TimeOfDay {
    /// # Errors
    /// Returns an error for an hour past 23 or a minute past 59.
    pub const fn new(hour: u8, minute: u8) -> Result<Self, TimeOfDayError> {
        if hour >= HOURS_PER_DAY {
            Err(TimeOfDayError::Hour(hour))
        } else if minute >= MINUTES_PER_HOUR {
            Err(TimeOfDayError::Minute(minute))
        } else {
            Ok(Self { hour, minute })
        }
    }

    #[must_use]
    pub const fn hour(self) -> u8 {
        self.hour
    }

    #[must_use]
    pub const fn minute(self) -> u8 {
        self.minute
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TimeOfDayError {
    Hour(u8),
    Minute(u8),
}

impl Display for TimeOfDayError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Hour(hour) => write!(formatter, "hour {hour} is not an hour of the day"),
            Self::Minute(minute) => write!(formatter, "minute {minute} is not a minute of an hour"),
        }
    }
}

impl Error for TimeOfDayError {}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HourCycle {
    TwelveHour,
    TwentyFourHour,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Clock {
    pub time: TimeOfDay,
    pub hour_cycle: HourCycle,
}

impl Clock {
    #[must_use]
    pub const fn half_of_day(self) -> Option<HalfOfDay> {
        match self.hour_cycle {
            HourCycle::TwentyFourHour => None,
            HourCycle::TwelveHour if self.time.hour < HOURS_PER_HALF_DAY => Some(HalfOfDay::Am),
            HourCycle::TwelveHour => Some(HalfOfDay::Pm),
        }
    }
}

impl Display for Clock {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        let (hour, minute) = (self.time.hour, self.time.minute);
        match self.hour_cycle {
            HourCycle::TwentyFourHour => write!(formatter, "{hour:02}:{minute:02}"),
            HourCycle::TwelveHour => {
                let hour = match hour % HOURS_PER_HALF_DAY {
                    0 => HOURS_PER_HALF_DAY,
                    hour => hour,
                };
                write!(formatter, "{hour}:{minute:02}")
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HalfOfDay {
    Am,
    Pm,
}

impl Display for HalfOfDay {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Am => "AM",
            Self::Pm => "PM",
        })
    }
}
