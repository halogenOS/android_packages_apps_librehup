// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::rc::Rc;
use std::time::Duration;

use fixed_decimal::{Decimal, FloatPrecision, SignedRoundingMode, UnsignedRoundingMode};
use icu_decimal::DecimalFormatter;
use icu_decimal::options::DecimalFormatterOptions;
use icu_locale_core::Locale;
use icu_provider::DataError;
use librehup_language::Language;
use librehup_settings_core::{Clock, HourCycle, TimeOfDay};
use librehup_templated_apps::{ShownDistance, ShownDistanceUnit, TravelEstimate, ZonedTime};

use crate::words::{HalfOfDayValues, HoursAndMinutesValues, Words};

const BETWEEN_PARTS: &str = " · ";

const SECONDS_PER_MINUTE: u64 = 60;
const MINUTES_PER_HOUR: u64 = 60;

#[derive(Clone)]
pub(crate) struct TemplatedAppsText {
    pub words: &'static Words,
    decimals: Rc<DecimalFormatter>,
}

impl TemplatedAppsText {
    pub(crate) fn new(locale: &Locale, language: Language) -> Result<Self, DataError> {
        let decimals =
            DecimalFormatter::try_new(locale.into(), DecimalFormatterOptions::default())?;
        Ok(Self {
            words: Words::of(language),
            decimals: Rc::new(decimals),
        })
    }

    pub(crate) fn distance(&self, distance: ShownDistance) -> Option<String> {
        let decimals = i16::try_from(distance.unit.decimals()).ok()?;
        let mut value = Decimal::try_from_f64(distance.value, FloatPrecision::RoundTrip).ok()?;
        value.round_with_mode(
            -decimals,
            SignedRoundingMode::Unsigned(UnsignedRoundingMode::HalfExpand),
        );
        value.absolute.pad_end(-decimals);
        let shown = self.decimals.format_to_string(&value);
        let words = self.words;
        Some(match distance.unit {
            ShownDistanceUnit::Meters => words.meters.with(&shown),
            ShownDistanceUnit::Kilometers | ShownDistanceUnit::KilometersOneDecimal => {
                words.kilometers.with(&shown)
            }
            ShownDistanceUnit::Miles | ShownDistanceUnit::MilesOneDecimal => {
                words.miles.with(&shown)
            }
            ShownDistanceUnit::Feet => words.feet.with(&shown),
            ShownDistanceUnit::Yards => words.yards.with(&shown),
        })
    }

    pub(crate) fn time_left(&self, left: Duration) -> String {
        let minutes = (left.as_secs() + SECONDS_PER_MINUTE / 2) / SECONDS_PER_MINUTE;
        let (hours, minutes) = (minutes / MINUTES_PER_HOUR, minutes % MINUTES_PER_HOUR);
        if hours == 0 {
            self.words.minutes.with(minutes)
        } else {
            (self.words.hours_and_minutes).with(HoursAndMinutesValues {
                hours: &hours,
                minutes: &minutes,
            })
        }
    }

    pub(crate) fn time_of_day(&self, at: ZonedTime, hour_cycle: HourCycle) -> Option<String> {
        let (hour, minute) = at.hour_and_minute()?;
        let clock = Clock {
            time: TimeOfDay::new(hour, minute).ok()?,
            hour_cycle,
        };
        Some(match clock.half_of_day() {
            Some(half) => (self.words.half_of_day).with(HalfOfDayValues {
                time: &clock,
                half: &half,
            }),
            None => clock.to_string(),
        })
    }

    pub(crate) fn estimate(
        &self,
        estimate: &TravelEstimate,
        hour_cycle: Option<HourCycle>,
    ) -> String {
        let at = (estimate.arrival.zip(hour_cycle))
            .and_then(|(at, hour_cycle)| self.time_of_day(at, hour_cycle));
        let left = estimate.remaining_time.map(|left| self.time_left(left));
        let distance = (estimate.remaining_distance).and_then(|distance| self.distance(distance));
        [at, left, distance]
            .into_iter()
            .flatten()
            .collect::<Vec<String>>()
            .join(BETWEEN_PARTS)
    }
}
