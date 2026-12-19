// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};

use crate::{ChannelId, LinkError};

#[derive(Debug)]
pub enum RouterError<E> {
    ChannelAlreadyClaimed(ChannelId),
    UnknownChannel(ChannelId),
    ChannelNotOpen(ChannelId),
    ChannelClosed(ChannelId),
    CommandMismatch(ChannelId),
    ServiceBeforeDiscovery(ChannelId),
    PlaintextMessageRejected { channel: ChannelId, id: u16 },
    Link(LinkError),
    Service { channel: ChannelId, error: E },
    RouterFailed,
}

impl<E> Display for RouterError<E> {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ChannelAlreadyClaimed(channel) => {
                write!(formatter, "channel {} is already claimed", channel.number())
            }
            Self::UnknownChannel(channel) => {
                write!(formatter, "channel {} is not registered", channel.number())
            }
            Self::ChannelNotOpen(channel) => {
                write!(formatter, "channel {} is not open", channel.number())
            }
            Self::ChannelClosed(channel) => {
                write!(formatter, "channel {} is closed", channel.number())
            }
            Self::CommandMismatch(channel) => {
                write!(
                    formatter,
                    "command does not address channel {}",
                    channel.number()
                )
            }
            Self::ServiceBeforeDiscovery(channel) => {
                write!(
                    formatter,
                    "channel {} sent data before discovery",
                    channel.number()
                )
            }
            Self::PlaintextMessageRejected { channel, id } => write!(
                formatter,
                "service on channel {} rejects plaintext message {id}",
                channel.number()
            ),
            Self::Link(_) => {
                formatter.write_str("the service router cannot use the encrypted link")
            }
            Self::Service { channel, .. } => {
                write!(formatter, "service on channel {} failed", channel.number())
            }
            Self::RouterFailed => formatter.write_str("service router has failed"),
        }
    }
}

impl<E: StdError + 'static> StdError for RouterError<E> {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Link(error) => Some(error),
            Self::Service { error, .. } => Some(error),
            _ => None,
        }
    }
}

impl<E> From<LinkError> for RouterError<E> {
    fn from(error: LinkError) -> Self {
        Self::Link(error)
    }
}
