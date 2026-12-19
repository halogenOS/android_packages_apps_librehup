// SPDX-License-Identifier: GPL-3.0-only
use std::fmt::{Debug, Display, Formatter};

#[derive(Clone, Eq, PartialEq)]
pub struct Passphrase(String);

impl Passphrase {
    fn new(value: String) -> Option<Self> {
        let valid =
            (8..=63).contains(&value.len()) && value.bytes().all(|byte| (32..=126).contains(&byte));
        valid.then_some(Self(value))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Debug for Passphrase {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Passphrase([redacted])")
    }
}

impl Display for Passphrase {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("[redacted]")
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SecurityMode {
    Wpa2Personal,
    WpaWpa2Personal,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MacAddress(String);

impl MacAddress {
    fn new(value: String) -> Option<Self> {
        let valid = value.len() == 17
            && value.bytes().enumerate().all(|(index, byte)| {
                if index % 3 == 2 {
                    byte == b':'
                } else {
                    byte.is_ascii_hexdigit()
                }
            });
        valid.then_some(Self(value))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Eq, PartialEq)]
pub struct AccessPoint {
    ssid: String,
    passphrase: Passphrase,
    bssid: Option<MacAddress>,
    security: SecurityMode,
}

impl AccessPoint {
    #[must_use]
    pub fn new(
        ssid: String,
        passphrase: String,
        bssid: Option<String>,
        security: SecurityMode,
    ) -> Option<Self> {
        if !(1..=32).contains(&ssid.len()) {
            return None;
        }
        let bssid = match bssid {
            Some(value) => Some(MacAddress::new(value)?),
            None => None,
        };
        Some(Self {
            ssid,
            passphrase: Passphrase::new(passphrase)?,
            bssid,
            security,
        })
    }

    #[must_use]
    pub fn ssid(&self) -> &str {
        &self.ssid
    }

    #[must_use]
    pub const fn passphrase(&self) -> &Passphrase {
        &self.passphrase
    }

    #[must_use]
    pub const fn bssid(&self) -> Option<&MacAddress> {
        self.bssid.as_ref()
    }

    #[must_use]
    pub const fn security(&self) -> SecurityMode {
        self.security
    }
}

impl Debug for AccessPoint {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("AccessPoint([redacted])")
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProjectionEndpoint {
    address: String,
    port: u16,
}

impl ProjectionEndpoint {
    pub(crate) fn new(address: String, port: i32) -> Option<Self> {
        if address.trim().is_empty() {
            return None;
        }
        let port = u16::try_from(port).ok().filter(|port| *port != 0)?;
        Some(Self { address, port })
    }

    #[must_use]
    pub fn address(&self) -> &str {
        &self.address
    }

    #[must_use]
    pub const fn port(&self) -> u16 {
        self.port
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Frequency(i32);

impl Frequency {
    #[must_use]
    pub const fn new(megahertz: i32) -> Self {
        Self(megahertz)
    }

    #[must_use]
    pub const fn megahertz(self) -> i32 {
        self.0
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BootstrapParameters {
    access_point: AccessPoint,
    endpoint: ProjectionEndpoint,
    announced_frequency: Option<Frequency>,
}

impl BootstrapParameters {
    pub(crate) fn new(
        access_point: AccessPoint,
        endpoint: ProjectionEndpoint,
        announced_frequency: Option<Frequency>,
    ) -> Self {
        Self {
            access_point,
            endpoint,
            announced_frequency,
        }
    }

    #[must_use]
    pub const fn access_point(&self) -> &AccessPoint {
        &self.access_point
    }

    #[must_use]
    pub const fn endpoint(&self) -> &ProjectionEndpoint {
        &self.endpoint
    }

    #[must_use]
    pub const fn announced_frequency(&self) -> Option<Frequency> {
        self.announced_frequency
    }
}
