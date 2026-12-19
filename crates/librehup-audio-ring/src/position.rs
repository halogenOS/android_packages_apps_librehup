// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Position(i64);

impl Position {
    pub const START: Self = Self(0);

    #[must_use]
    pub const fn bytes(self) -> u64 {
        self.0.unsigned_abs()
    }

    #[must_use]
    pub const fn stored(self) -> i64 {
        self.0
    }

    #[must_use]
    pub fn after(self, bytes: impl TryInto<i64>) -> Self {
        Self(
            bytes
                .try_into()
                .ok()
                .and_then(|bytes| self.0.checked_add(bytes))
                .unwrap_or(i64::MAX),
        )
    }

    #[must_use]
    pub fn since(self, earlier: Self) -> Option<u64> {
        u64::try_from(self.0 - earlier.0).ok()
    }
}

impl TryFrom<i64> for Position {
    type Error = Malformed;

    fn try_from(stored: i64) -> Result<Self, Self::Error> {
        (stored >= 0).then_some(Self(stored)).ok_or(Malformed)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Malformed;

impl Display for Malformed {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("a value lies outside the contract")
    }
}

impl StdError for Malformed {}
