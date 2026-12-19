// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::num::TryFromIntError;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ResamplerUnaddressable {
    pub from: u32,
    pub to: u32,
    pub cause: TryFromIntError,
}

impl Display for ResamplerUnaddressable {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "the resampler from {} Hz to {} Hz counts more positions than the machine addresses",
            self.from, self.to
        )
    }
}

impl StdError for ResamplerUnaddressable {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        Some(&self.cause)
    }
}
