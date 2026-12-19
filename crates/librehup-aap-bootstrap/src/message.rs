// SPDX-License-Identifier: GPL-3.0-only
use crate::{AccessPoint, Error, SecurityMode};

pub(crate) const START_REQUEST: u16 = 1;
pub(crate) const INFORMATION_REQUEST: u16 = 2;
pub(crate) const INFORMATION_RESPONSE: u16 = 3;
pub(crate) const VERSION_REQUEST: u16 = 4;
pub(crate) const VERSION_RESPONSE: u16 = 5;
pub(crate) const CONNECT_STATUS: u16 = 6;
pub(crate) const START_RESPONSE: u16 = 7;
pub(crate) const PING_REQUEST: u16 = 8;
pub(crate) const PING_RESPONSE: u16 = 9;
pub(crate) const UNKNOWN_SERIAL: &str = "unknown";

#[derive(prost::Message)]
pub(crate) struct VersionRequest {
    #[prost(int32, optional, tag = "1")]
    pub(crate) major: Option<i32>,
    #[prost(int32, optional, tag = "2")]
    pub(crate) minor: Option<i32>,
}

#[derive(prost::Message)]
pub(crate) struct FrequencyAnnouncement {
    #[prost(int32, optional, tag = "4")]
    pub(crate) megahertz: Option<i32>,
}

#[derive(prost::Message)]
pub(crate) struct VersionResponse {
    #[prost(int32, required, tag = "1")]
    pub(crate) major: i32,
    #[prost(int32, required, tag = "2")]
    pub(crate) minor: i32,
    #[prost(string, tag = "3")]
    pub(crate) serial: String,
    #[prost(int32, required, tag = "4")]
    pub(crate) status: i32,
}

#[derive(prost::Message)]
pub(crate) struct StartRequest {
    #[prost(string, tag = "1")]
    pub(crate) address: String,
    #[prost(int32, tag = "2")]
    pub(crate) port: i32,
}

#[derive(prost::Message)]
pub(crate) struct StartResponse {
    #[prost(string, optional, tag = "1")]
    pub(crate) address: Option<String>,
    #[prost(int32, optional, tag = "2")]
    pub(crate) port: Option<i32>,
    #[prost(int32, optional, tag = "3")]
    pub(crate) status: Option<i32>,
}

#[derive(prost::Message)]
pub(crate) struct InformationResponse {
    #[prost(string, optional, tag = "1")]
    pub(crate) ssid: Option<String>,
    #[prost(string, optional, tag = "2")]
    pub(crate) passphrase: Option<String>,
    #[prost(string, optional, tag = "3")]
    pub(crate) bssid: Option<String>,
    #[prost(int32, optional, tag = "4")]
    pub(crate) security: Option<i32>,
    #[prost(int32, optional, tag = "5")]
    pub(crate) access_point_type: Option<i32>,
}

impl InformationResponse {
    pub(crate) fn into_access_point(self) -> Result<AccessPoint, Error> {
        let malformed = || Error::MalformedMessage {
            id: INFORMATION_RESPONSE,
        };
        let ssid = self.ssid.ok_or_else(malformed)?;
        let passphrase = self.passphrase.ok_or_else(malformed)?;
        let bssid = self.bssid;
        let security = match self.security.ok_or_else(malformed)? {
            8 => SecurityMode::Wpa2Personal,
            12 => SecurityMode::WpaWpa2Personal,
            _ => return Err(Error::UnsupportedSetup),
        };
        if self
            .access_point_type
            .is_some_and(|wire| !matches!(wire, 0 | 1))
        {
            return Err(Error::UnsupportedSetup);
        }
        AccessPoint::new(ssid, passphrase, bssid, security).ok_or_else(malformed)
    }
}

#[derive(prost::Message)]
pub(crate) struct ConnectStatusMessage {
    #[prost(int32, required, tag = "1")]
    pub(crate) status: i32,
}
