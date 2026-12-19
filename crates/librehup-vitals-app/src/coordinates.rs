// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error;
use std::fmt::{Display, Formatter};

use fixed_decimal::{Decimal, FloatPrecision, SignedRoundingMode, UnsignedRoundingMode};
use icu_decimal::DecimalFormatter;
use icu_decimal::options::DecimalFormatterOptions;
use icu_locale_core::Locale;
use icu_provider::DataError;

const DECIMALS: i16 = 5;

#[derive(Clone, Debug, PartialEq)]
pub struct Coordinate(Decimal);

impl Coordinate {
    pub(crate) fn of(degrees: f64) -> Option<Self> {
        let mut decimal = Decimal::try_from_f64(degrees, FloatPrecision::RoundTrip).ok()?;
        decimal.round_with_mode(
            -DECIMALS,
            SignedRoundingMode::Unsigned(UnsignedRoundingMode::HalfEven),
        );
        decimal.absolute.pad_end(-DECIMALS);
        Some(Self(decimal))
    }
}

#[derive(Clone, Debug)]
pub struct CoordinateFormat(DecimalFormatter);

impl CoordinateFormat {
    /// # Errors
    /// Returns an error when the decimal format of `locale` cannot be loaded.
    pub fn new(locale: &Locale) -> Result<Self, CoordinateFormatError> {
        DecimalFormatter::try_new(locale.into(), DecimalFormatterOptions::default())
            .map(Self)
            .map_err(CoordinateFormatError::LoadDecimalFormat)
    }

    #[must_use]
    pub fn format(&self, coordinate: &Coordinate) -> String {
        self.0.format_to_string(&coordinate.0)
    }
}

#[derive(Debug)]
pub enum CoordinateFormatError {
    LoadDecimalFormat(DataError),
}

impl Display for CoordinateFormatError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::LoadDecimalFormat(_) => "cannot load the decimal format of the locale",
        })
    }
}

impl Error for CoordinateFormatError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::LoadDecimalFormat(source) => Some(source),
        }
    }
}
