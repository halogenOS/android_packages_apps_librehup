// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};

use crate::FragmentKind;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Error {
    UnknownFlagBits(u8),
    PayloadTooLong {
        length: usize,
    },
    MissingTotalLength(FragmentKind),
    UnexpectedTotalLength(FragmentKind),
    InvalidFirstFragmentLength {
        declared: u32,
        actual: u32,
    },
    TotalLengthNotRepresentable(u32),
    DuplicateFirstFragment {
        channel: u8,
    },
    ContinuationWithoutFirst {
        channel: u8,
        kind: FragmentKind,
    },
    CompleteMessageInterruptsFragments {
        channel: u8,
    },
    FragmentFlagsChanged {
        channel: u8,
    },
    FragmentExceedsTotalLength {
        channel: u8,
        declared: usize,
        actual: usize,
    },
    LastFragmentLengthMismatch {
        channel: u8,
        declared: usize,
        actual: usize,
    },
    MissingMessageId {
        channel: u8,
    },
    MessageTooLong {
        length: usize,
    },
    PlaintextMessageMarkedEncrypted,
}

impl Display for Error {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownFlagBits(flags) => {
                write!(formatter, "unknown AAP flag bits in {flags:#04x}")
            }
            Self::PayloadTooLong { length } => {
                write!(
                    formatter,
                    "frame payload length {length} exceeds the wire limit"
                )
            }
            Self::MissingTotalLength(kind) => {
                write!(formatter, "{kind:?} frame requires a total length")
            }
            Self::UnexpectedTotalLength(kind) => {
                write!(formatter, "{kind:?} frame must not carry a total length")
            }
            Self::InvalidFirstFragmentLength { declared, actual } => write!(
                formatter,
                "first fragment of length {actual} reaches declared total {declared}"
            ),
            Self::TotalLengthNotRepresentable(total) => {
                write!(
                    formatter,
                    "declared total length {total} is not representable"
                )
            }
            Self::DuplicateFirstFragment { channel } => {
                write!(
                    formatter,
                    "channel {channel} received a duplicate first fragment"
                )
            }
            Self::ContinuationWithoutFirst { channel, kind } => {
                write!(
                    formatter,
                    "channel {channel} received {kind:?} without a first fragment"
                )
            }
            Self::CompleteMessageInterruptsFragments { channel } => write!(
                formatter,
                "complete message interrupts fragmented message on channel {channel}"
            ),
            Self::FragmentFlagsChanged { channel } => {
                write!(
                    formatter,
                    "control or encryption flags changed on channel {channel}"
                )
            }
            Self::FragmentExceedsTotalLength {
                channel,
                declared,
                actual,
            } => write!(
                formatter,
                "fragments on channel {channel} reach {actual} bytes beyond total {declared}"
            ),
            Self::LastFragmentLengthMismatch {
                channel,
                declared,
                actual,
            } => write!(
                formatter,
                "last fragment on channel {channel} reaches {actual} bytes instead of {declared}"
            ),
            Self::MissingMessageId { channel } => {
                write!(formatter, "message on channel {channel} has no message ID")
            }
            Self::MessageTooLong { length } => {
                write!(
                    formatter,
                    "message payload length {length} exceeds the wire limit"
                )
            }
            Self::PlaintextMessageMarkedEncrypted => {
                formatter.write_str("plaintext message cannot be encoded as encrypted")
            }
        }
    }
}

impl StdError for Error {}
