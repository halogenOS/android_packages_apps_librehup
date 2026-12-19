// SPDX-License-Identifier: GPL-3.0-only
use std::convert::Infallible;
use std::fmt::{Debug, Display, Formatter};
use std::time::Duration;

use librehup_aap_protocol::{ChannelId, Message, Offer, Outbox, Service};
use librehup_aap_registry::{ServiceCommand, ServiceEvent};
use prost::Message as _;

const CREDENTIALS_REQUEST: u16 = 0x8001;
const CREDENTIALS_RESPONSE: u16 = 0x8002;

#[derive(prost::Message)]
struct Channel {
    #[prost(message, optional, tag = "14")]
    wifi_projection: Option<WifiProjectionDescriptor>,
}

#[derive(prost::Message)]
struct WifiProjectionDescriptor {
    #[prost(string, optional, tag = "1")]
    vehicle_wifi_bssid: Option<String>,
}

#[derive(prost::Message)]
struct WifiCredentials {
    #[prost(string, optional, tag = "1")]
    vehicle_wifi_password: Option<String>,
    #[prost(int32, optional, tag = "2")]
    vehicle_wifi_security_mode: Option<i32>,
    #[prost(string, optional, tag = "3")]
    vehicle_wifi_ssid: Option<String>,
    #[prost(int32, optional, tag = "5")]
    access_point_type: Option<i32>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AccessPoint {
    pub ssid: Option<String>,
    pub password: Option<Password>,
    pub bssid: Option<String>,
    pub security_mode: Option<SecurityMode>,
    pub access_point_type: Option<AccessPointType>,
    pub bluetooth_address: Option<String>,
}

#[derive(Clone, Eq, PartialEq)]
pub struct Password(String);

impl Password {
    #[must_use]
    pub fn new(password: String) -> Self {
        Self(password)
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Debug for Password {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Password([redacted])")
    }
}

impl Display for Password {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("[redacted]")
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SecurityMode {
    Unknown(i32),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AccessPointType {
    Unknown(i32),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WifiProjectionCommand {}

impl ServiceCommand for WifiProjectionCommand {
    const SERVICE: &'static str = "Wi-Fi projection service";
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum WifiProjectionEvent {
    AccessPoint(AccessPoint),
    OpenRefused,
    MalformedCredentials,
}

impl ServiceEvent for WifiProjectionEvent {}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Stage {
    AwaitingOpen,
    AwaitingCredentials,
    Done,
}

pub struct WifiProjectionService {
    bssid: Option<String>,
    bluetooth_address: Option<String>,
    stage: Stage,
}

impl WifiProjectionService {
    #[must_use]
    pub fn select(offers: &[Offer], bluetooth_address: Option<&str>) -> Option<(ChannelId, Self)> {
        offers.iter().find_map(|offer| {
            let descriptor = Channel::decode(offer.record.as_slice())
                .ok()?
                .wifi_projection?;
            Some((
                offer.channel,
                Self {
                    bssid: descriptor.vehicle_wifi_bssid,
                    bluetooth_address: bluetooth_address.map(str::to_owned),
                    stage: Stage::AwaitingOpen,
                },
            ))
        })
    }
}

impl Service for WifiProjectionService {
    type Command = WifiProjectionCommand;
    type Error = Infallible;
    type Event = WifiProjectionEvent;

    fn opened(&mut self, _now: Duration, out: &mut Outbox<Self::Event>) -> Result<(), Self::Error> {
        if self.stage == Stage::AwaitingOpen {
            self.stage = Stage::AwaitingCredentials;
            out.send(CREDENTIALS_REQUEST, Vec::new());
        }
        Ok(())
    }

    fn refused(&mut self, out: &mut Outbox<Self::Event>) {
        self.stage = Stage::Done;
        out.emit(WifiProjectionEvent::OpenRefused);
    }

    fn receive(
        &mut self,
        message: &Message,
        _now: Duration,
        out: &mut Outbox<Self::Event>,
    ) -> Result<(), Self::Error> {
        if self.stage != Stage::AwaitingCredentials || message.id() != CREDENTIALS_RESPONSE {
            return Ok(());
        }
        self.stage = Stage::Done;
        match WifiCredentials::decode(message.body()) {
            Ok(credentials) => out.emit(WifiProjectionEvent::AccessPoint(AccessPoint {
                ssid: credentials.vehicle_wifi_ssid,
                password: credentials.vehicle_wifi_password.map(Password::new),
                bssid: self.bssid.take(),
                security_mode: credentials
                    .vehicle_wifi_security_mode
                    .map(SecurityMode::Unknown),
                access_point_type: credentials.access_point_type.map(AccessPointType::Unknown),
                bluetooth_address: self.bluetooth_address.take(),
            })),
            Err(_) => out.emit(WifiProjectionEvent::MalformedCredentials),
        }
        Ok(())
    }

    fn command(
        &mut self,
        command: Self::Command,
        _now: Duration,
        _out: &mut Outbox<Self::Event>,
    ) -> Result<(), Self::Error> {
        match command {}
    }
}
