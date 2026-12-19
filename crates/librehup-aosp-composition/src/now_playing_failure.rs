// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::io;
use std::num::TryFromIntError;

use crate::platform_covers::CoverError;
use crate::vehicle_services::CommandFailure;

#[derive(Debug)]
pub enum NowPlayingFailure {
    Clock(TryFromIntError),
    CoverDescriptor(io::Error),
    Cover(CoverError),
    CoversStopped,
    Command(CommandFailure),
}

impl Display for NowPlayingFailure {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Clock(_) => "cannot read the clocks for the position of the track that plays",
            Self::CoverDescriptor(_) => "cannot duplicate the descriptor of the cover that plays",
            Self::Cover(_) => "cannot read the cover of the track that plays",
            Self::CoversStopped => "the thread that reads covers stopped",
            Self::Command(_) => "cannot send the track that plays to the AAP session",
        })
    }
}

impl StdError for NowPlayingFailure {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Clock(error) => Some(error),
            Self::CoverDescriptor(error) => Some(error),
            Self::Cover(error) => Some(error),
            Self::CoversStopped => None,
            Self::Command(error) => Some(error),
        }
    }
}
