// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};

use crate::{CertificateError, Error, SecurityError};

#[derive(Debug)]
pub enum SetupError {
    Framing(Error),
    Security(SecurityError),
    UnsupportedMajorVersion { received: u16 },
    UnsupportedMinorVersion { received: u16 },
    InvalidVersionRequestLength { actual: usize },
    UnexpectedMessage { expected: u16, received: u16 },
    SetupAlreadyComplete,
    SetupFailed,
    EmptyTlsHandshake,
    ApplicationDataDuringHandshake,
    TlsProtocolVersions(rustls::Error),
    TlsIdentity(rustls::Error),
    Generate(CertificateError),
    AuthenticationBeforeTls,
    EncryptedTrafficBeforeTls,
    PlaintextServiceTraffic { channel: u8 },
    ServiceTrafficBeforeAuthentication { channel: u8 },
    DecodeAuthenticationStatus(prost::DecodeError),
    MissingAuthenticationStatus,
    AuthenticationRejected { status: i32 },
}

impl Display for SetupError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Framing(_) => {
                formatter.write_str("message framing during authenticated setup failed")
            }
            Self::Security(_) => formatter.write_str("TLS during authenticated setup failed"),
            Self::UnsupportedMajorVersion { received } => {
                write!(formatter, "unsupported AAP major version {received}")
            }
            Self::UnsupportedMinorVersion { received } => {
                write!(formatter, "unsupported AAP minor version {received}")
            }
            Self::InvalidVersionRequestLength { actual } => {
                write!(formatter, "version request has {actual} bytes instead of 4")
            }
            Self::UnexpectedMessage { expected, received } => write!(
                formatter,
                "received message {received} while expecting message {expected}"
            ),
            Self::SetupAlreadyComplete => {
                formatter.write_str("authenticated setup is already complete")
            }
            Self::SetupFailed => formatter.write_str("authenticated setup has failed"),
            Self::EmptyTlsHandshake => formatter.write_str("TLS handshake message is empty"),
            Self::ApplicationDataDuringHandshake => {
                formatter.write_str("application data arrived in a TLS handshake message")
            }
            Self::TlsProtocolVersions(_) => {
                formatter.write_str("cannot select TLS 1.2 as the protocol version")
            }
            Self::TlsIdentity(_) => {
                formatter.write_str("cannot use the certificate and private key for TLS")
            }
            Self::Generate(_) => formatter.write_str("cannot generate the projection identity"),
            Self::AuthenticationBeforeTls => {
                formatter.write_str("authentication was attempted before TLS completion")
            }
            Self::EncryptedTrafficBeforeTls => {
                formatter.write_str("encrypted traffic arrived before TLS completion")
            }
            Self::PlaintextServiceTraffic { channel } => {
                write!(formatter, "plaintext service traffic on channel {channel}")
            }
            Self::ServiceTrafficBeforeAuthentication { channel } => {
                write!(
                    formatter,
                    "service traffic on channel {channel} before authentication"
                )
            }
            Self::DecodeAuthenticationStatus(_) => {
                formatter.write_str("cannot decode authentication status")
            }
            Self::MissingAuthenticationStatus => {
                formatter.write_str("authentication status is missing")
            }
            Self::AuthenticationRejected { status } => {
                write!(
                    formatter,
                    "receiver rejected authentication with status {status}"
                )
            }
        }
    }
}

impl SetupError {
    #[must_use]
    pub const fn rejects_identity(&self) -> bool {
        match self {
            Self::AuthenticationRejected { .. } => true,
            Self::Security(error) => error.rejects_identity(),
            Self::Framing(_)
            | Self::UnsupportedMajorVersion { .. }
            | Self::UnsupportedMinorVersion { .. }
            | Self::InvalidVersionRequestLength { .. }
            | Self::UnexpectedMessage { .. }
            | Self::SetupAlreadyComplete
            | Self::SetupFailed
            | Self::EmptyTlsHandshake
            | Self::ApplicationDataDuringHandshake
            | Self::TlsProtocolVersions(_)
            | Self::TlsIdentity(_)
            | Self::Generate(_)
            | Self::AuthenticationBeforeTls
            | Self::EncryptedTrafficBeforeTls
            | Self::PlaintextServiceTraffic { .. }
            | Self::ServiceTrafficBeforeAuthentication { .. }
            | Self::DecodeAuthenticationStatus(_)
            | Self::MissingAuthenticationStatus => false,
        }
    }
}

impl StdError for SetupError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Framing(error) => Some(error),
            Self::Security(error) => Some(error),
            Self::TlsProtocolVersions(error) | Self::TlsIdentity(error) => Some(error),
            Self::Generate(error) => Some(error),
            Self::DecodeAuthenticationStatus(error) => Some(error),
            _ => None,
        }
    }
}

impl From<Error> for SetupError {
    fn from(error: Error) -> Self {
        Self::Framing(error)
    }
}

impl From<SecurityError> for SetupError {
    fn from(error: SecurityError) -> Self {
        Self::Security(error)
    }
}
