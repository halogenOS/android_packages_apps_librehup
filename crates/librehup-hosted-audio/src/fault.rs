// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};

use crate::{Malformed, OutsideRing, Position, SentFormatRefusal, Source, StreamEnd};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ContractBreach {
    Malformed(Malformed),
    WritePosition {
        from: Position,
        written: Position,
    },
    NotAtFrame(Position),
    MovedElsewhere {
        stopped: Position,
        moved_at: Position,
    },
    FormatChangeAway(Away),
    EndMarkAway(Away),
    UnsupportedFormat(SentFormatRefusal),
    OutsideRing(OutsideRing),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Away {
    pub sent: Position,
    pub written: Position,
}

impl From<Malformed> for ContractBreach {
    fn from(malformed: Malformed) -> Self {
        Self::Malformed(malformed)
    }
}

impl From<OutsideRing> for ContractBreach {
    fn from(outside: OutsideRing) -> Self {
        Self::OutsideRing(outside)
    }
}

impl Display for ContractBreach {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Malformed(_) => formatter.write_str("the app wrote a value outside the contract"),
            Self::WritePosition { from, written } => write!(
                formatter,
                "the write position {} lies outside the ring after {}",
                written.bytes(),
                from.bytes()
            ),
            Self::NotAtFrame(position) => write!(
                formatter,
                "the position {} lies inside a frame",
                position.bytes()
            ),
            Self::MovedElsewhere { stopped, moved_at } => write!(
                formatter,
                "the app moved into the next ring at {} after it stopped writing at {}",
                moved_at.bytes(),
                stopped.bytes()
            ),
            Self::FormatChangeAway(away) => write!(
                formatter,
                "the format changes at {}, away from the write position {}",
                away.sent.bytes(),
                away.written.bytes()
            ),
            Self::EndMarkAway(away) => write!(
                formatter,
                "the end is marked at {}, away from the write position {}",
                away.sent.bytes(),
                away.written.bytes()
            ),
            Self::UnsupportedFormat(_) => {
                formatter.write_str("the app changed to a format that librehup does not play")
            }
            Self::OutsideRing(_) => formatter.write_str("the audio lies outside the ring"),
        }
    }
}

impl StdError for ContractBreach {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Malformed(error) => Some(error),
            Self::OutsideRing(error) => Some(error),
            Self::WritePosition { .. }
            | Self::NotAtFrame(_)
            | Self::MovedElsewhere { .. }
            | Self::FormatChangeAway(_)
            | Self::EndMarkAway(_)
            | Self::UnsupportedFormat(_) => None,
        }
    }
}

#[derive(Debug)]
pub enum StreamFault<E> {
    Breach(ContractBreach),
    Convert(E),
}

impl<E> StreamFault<E> {
    pub(crate) const fn end(&self) -> StreamEnd {
        match self {
            Self::Breach(_) => StreamEnd::Invalid,
            Self::Convert(_) => StreamEnd::Gone,
        }
    }
}

impl<E> From<ContractBreach> for StreamFault<E> {
    fn from(breach: ContractBreach) -> Self {
        Self::Breach(breach)
    }
}

impl<E> From<Malformed> for StreamFault<E> {
    fn from(malformed: Malformed) -> Self {
        Self::Breach(malformed.into())
    }
}

impl<E> Display for StreamFault<E> {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Breach(_) => "the app broke the contract of its stream",
            Self::Convert(_) => "the converter failed on the stream",
        })
    }
}

impl<E: StdError + 'static> StdError for StreamFault<E> {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Breach(breach) => Some(breach),
            Self::Convert(error) => Some(error),
        }
    }
}

#[derive(Debug)]
pub struct StreamFailure<E> {
    pub source: Source,
    pub fault: StreamFault<E>,
}

impl<E> Display for StreamFailure<E> {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self.source {
            Source::App(binding) => write!(
                formatter,
                "the audio stream of hosted app binding {} ended",
                binding.as_i64()
            ),
            Source::OtherDeviceApps => {
                formatter.write_str("the audio stream captured from the other apps ended")
            }
            Source::DeviceOutput(output) => write!(
                formatter,
                "the audio stream of device app output {} ended",
                output.as_u64()
            ),
        }
    }
}

impl<E: StdError + 'static> StdError for StreamFailure<E> {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        Some(&self.fault)
    }
}
