// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};

use crate::MediaError;

#[derive(Debug)]
pub enum VideoError {
    Stream(MediaError),
    DecodeFocus(prost::DecodeError),
    MergeUiConfig(prost::DecodeError),
    UiConfigReplyCountExhausted,
    FocusDeadlineExhausted,
}

impl Display for VideoError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Stream(_) => formatter.write_str("cannot process the video stream"),
            Self::DecodeFocus(_) => formatter.write_str("cannot decode video focus report"),
            Self::MergeUiConfig(_) => formatter.write_str("cannot merge display configuration"),
            Self::UiConfigReplyCountExhausted => {
                formatter.write_str("pending display configuration reply count is exhausted")
            }
            Self::FocusDeadlineExhausted => {
                formatter.write_str("video focus deadline is not representable")
            }
        }
    }
}

impl StdError for VideoError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Stream(error) => Some(error),
            Self::DecodeFocus(error) | Self::MergeUiConfig(error) => Some(error),
            Self::UiConfigReplyCountExhausted | Self::FocusDeadlineExhausted => None,
        }
    }
}

impl From<MediaError> for VideoError {
    fn from(error: MediaError) -> Self {
        Self::Stream(error)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NoVideoSink;

impl Display for NoVideoSink {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("the service cannot find a usable video sink for the main display")
    }
}

impl StdError for NoVideoSink {}
