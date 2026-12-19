// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};

use librehup_aap_media::NoVideoSink;

#[derive(Debug)]
pub enum VideoFailure {
    NoSink(NoVideoSink),
    OpenRefused,
}

impl Display for VideoFailure {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::NoSink(_) => "cannot select the video service of the vehicle",
            Self::OpenRefused => "the vehicle refused the video sink",
        })
    }
}

impl StdError for VideoFailure {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::NoSink(error) => Some(error),
            Self::OpenRefused => None,
        }
    }
}
