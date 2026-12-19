// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::net::{IpAddr, SocketAddr};
use std::num::NonZeroU16;
use std::str::FromStr;

use librehup_aap_bootstrap::ProjectionEndpoint;

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct BluetoothAddress(String);

impl BluetoothAddress {
    /// # Errors
    /// Rejects an address that is not six colon-separated hexadecimal octets.
    pub fn new(address: impl Into<String>) -> Result<Self, AddressError> {
        let address = address.into();
        let valid = address.len() == 17
            && address.bytes().enumerate().all(|(index, byte)| {
                if index % 3 == 2 {
                    byte == b':'
                } else {
                    byte.is_ascii_hexdigit()
                }
            });
        valid.then_some(Self(address)).ok_or(AddressError)
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    #[must_use]
    pub fn masked(&self) -> MaskedAddress<'_> {
        MaskedAddress(self)
    }
}

pub struct MaskedAddress<'a>(&'a BluetoothAddress);

impl Display for MaskedAddress<'_> {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        let last_two_bytes = self.0.0.get(12..).unwrap_or_default();
        write!(formatter, "XX:XX:XX:XX:{last_two_bytes}")
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AddressError;

impl Display for AddressError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("the Bluetooth address is not six colon-separated octets")
    }
}

impl StdError for AddressError {}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ProjectionAddress(SocketAddr);

impl ProjectionAddress {
    /// # Errors
    /// Rejects a non-numeric or unusable vehicle endpoint.
    pub fn new(address: &str, port: u16) -> Result<Self, EndpointError> {
        let address = IpAddr::from_str(address).map_err(EndpointError::InvalidAddress)?;
        let port = NonZeroU16::new(port).ok_or(EndpointError::ZeroPort)?;
        if address.is_unspecified() {
            return Err(EndpointError::Unspecified);
        }
        if address.is_loopback() {
            return Err(EndpointError::Loopback);
        }
        if address.is_multicast() {
            return Err(EndpointError::Multicast);
        }
        Ok(Self(SocketAddr::new(address, port.get())))
    }

    /// # Errors
    /// Rejects a non-numeric or unusable endpoint learned during bootstrap.
    pub fn from_endpoint(endpoint: &ProjectionEndpoint) -> Result<Self, EndpointError> {
        Self::new(endpoint.address(), endpoint.port())
    }

    #[must_use]
    pub const fn socket_addr(self) -> SocketAddr {
        self.0
    }
}

#[derive(Debug)]
pub enum EndpointError {
    InvalidAddress(std::net::AddrParseError),
    ZeroPort,
    Unspecified,
    Loopback,
    Multicast,
}

impl Display for EndpointError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidAddress(_) => {
                formatter.write_str("the projection endpoint is not a numeric IP address")
            }
            Self::ZeroPort => formatter.write_str("the projection endpoint port is zero"),
            Self::Unspecified => formatter.write_str("the projection endpoint is unspecified"),
            Self::Loopback => formatter.write_str("the projection endpoint is a loopback address"),
            Self::Multicast => formatter.write_str("the projection endpoint is multicast"),
        }
    }
}

impl StdError for EndpointError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::InvalidAddress(error) => Some(error),
            Self::ZeroPort | Self::Unspecified | Self::Loopback | Self::Multicast => None,
        }
    }
}
