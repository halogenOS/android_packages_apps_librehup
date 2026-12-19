// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Debug, Display, Formatter};

pub struct DecodeFailure(prost::DecodeError);

impl DecodeFailure {
    pub(crate) const fn new(cause: prost::DecodeError) -> Self {
        Self(cause)
    }
}

impl Debug for DecodeFailure {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("DecodeFailure([redacted])")
    }
}

impl Display for DecodeFailure {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("protobuf message decoding failed")
    }
}

impl StdError for DecodeFailure {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        Some(&self.0)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StartRefusal {
    InvalidHost,
    WifiIncorrectCredentials,
    ProjectionAlreadyStarted,
    VehicleWifiDisabled,
    VehicleWifiNetworkUnavailable,
    Unknown(i32),
}

impl Display for StartRefusal {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidHost => formatter.write_str("invalid host"),
            Self::WifiIncorrectCredentials => formatter.write_str("incorrect Wi-Fi credentials"),
            Self::ProjectionAlreadyStarted => formatter.write_str("projection already started"),
            Self::VehicleWifiDisabled => formatter.write_str("vehicle Wi-Fi disabled"),
            Self::VehicleWifiNetworkUnavailable => {
                formatter.write_str("vehicle Wi-Fi network unavailable")
            }
            Self::Unknown(wire) => write!(formatter, "unknown status {wire}"),
        }
    }
}

#[derive(Debug)]
pub enum Error {
    TruncatedFrame { remaining: usize },
    MessageDecodeFailed { id: u16, cause: DecodeFailure },
    MalformedMessage { id: u16 },
    UnsupportedVersion { major: i32, minor: i32 },
    UnsupportedSetup,
    StartRefused { status: StartRefusal },
    CheckPhone,
    OutboundFrameTooLong { id: u16, length: usize },
    PeerClosed,
    ClosedBeforeVehicleWifiStarted,
    HandshakeFailed,
    LinkClosed,
}

impl PartialEq for Error {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (
                Self::TruncatedFrame { remaining: left },
                Self::TruncatedFrame { remaining: right },
            ) => left == right,
            (
                Self::MessageDecodeFailed { id: left, .. },
                Self::MessageDecodeFailed { id: right, .. },
            )
            | (Self::MalformedMessage { id: left }, Self::MalformedMessage { id: right }) => {
                left == right
            }
            (
                Self::UnsupportedVersion {
                    major: left_major,
                    minor: left_minor,
                },
                Self::UnsupportedVersion {
                    major: right_major,
                    minor: right_minor,
                },
            ) => left_major == right_major && left_minor == right_minor,
            (Self::UnsupportedSetup, Self::UnsupportedSetup)
            | (Self::CheckPhone, Self::CheckPhone)
            | (Self::PeerClosed, Self::PeerClosed)
            | (Self::ClosedBeforeVehicleWifiStarted, Self::ClosedBeforeVehicleWifiStarted)
            | (Self::HandshakeFailed, Self::HandshakeFailed)
            | (Self::LinkClosed, Self::LinkClosed) => true,
            (Self::StartRefused { status: left }, Self::StartRefused { status: right }) => {
                left == right
            }
            (
                Self::OutboundFrameTooLong {
                    id: left_id,
                    length: left_length,
                },
                Self::OutboundFrameTooLong {
                    id: right_id,
                    length: right_length,
                },
            ) => left_id == right_id && left_length == right_length,
            _ => false,
        }
    }
}

impl Eq for Error {}

impl Display for Error {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TruncatedFrame { remaining } => {
                write!(
                    formatter,
                    "bootstrap frame ended with {remaining} buffered bytes"
                )
            }
            Self::MessageDecodeFailed { id, .. } => {
                write!(formatter, "bootstrap message {id} could not be decoded")
            }
            Self::MalformedMessage { id } => {
                write!(formatter, "bootstrap message {id} is malformed")
            }
            Self::UnsupportedVersion { major, minor } => {
                write!(
                    formatter,
                    "bootstrap setup version {major}.{minor} is unsupported"
                )
            }
            Self::UnsupportedSetup => formatter.write_str("bootstrap setup is unsupported"),
            Self::StartRefused { status } => {
                write!(
                    formatter,
                    "bootstrap start failed with receiver status {status}"
                )
            }
            Self::CheckPhone => formatter.write_str("check the device to continue bootstrap"),
            Self::OutboundFrameTooLong { id, length } => write!(
                formatter,
                "outbound bootstrap message {id} payload length {length} exceeds the wire limit"
            ),
            Self::PeerClosed => {
                formatter.write_str("receiver closed before reporting network parameters")
            }
            Self::ClosedBeforeVehicleWifiStarted => {
                formatter.write_str("receiver closed while its Wi-Fi had not started")
            }
            Self::HandshakeFailed => formatter.write_str("bootstrap handshake already failed"),
            Self::LinkClosed => formatter.write_str("bootstrap link is closed"),
        }
    }
}

impl StdError for Error {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::MessageDecodeFailed { cause, .. } => Some(cause),
            _ => None,
        }
    }
}
