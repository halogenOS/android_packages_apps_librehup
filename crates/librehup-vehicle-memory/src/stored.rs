// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};

use librehup_aap_bootstrap::{AccessPoint, Frequency, SecurityMode};
use serde::{Deserialize, Serialize};

use crate::{
    BluetoothAddress, PairedVehicle, ProjectionAddress, RememberedVehicle, ShortLinks, Trip,
    VehicleName, VehicleNetwork,
};

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

#[derive(Deserialize, Serialize)]
struct StoredVehicle {
    address: String,
    name: Option<String>,
    #[serde(default)]
    short_links_in_a_row: u32,
    #[serde(default)]
    link_unproven: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    requires_bluetooth_bootstrap: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    remembered_wifi_refusals: u32,
    #[serde(default)]
    trip: StoredTrip,
    network: Option<toml::Value>,
}

#[derive(Default, Deserialize, Serialize)]
struct StoredTrip {
    #[serde(default)]
    ended_on_vehicle: bool,
    #[serde(default)]
    needs_person: bool,
}

#[derive(Deserialize, Serialize)]
struct StoredNetwork {
    ssid: String,
    passphrase: String,
    bssid: Option<String>,
    security: StoredSecurity,
    endpoint_address: String,
    endpoint_port: u16,
    frequency_mhz: Option<i32>,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
enum StoredSecurity {
    Wpa2Personal,
    WpaWpa2Personal,
}

impl From<SecurityMode> for StoredSecurity {
    fn from(security: SecurityMode) -> Self {
        match security {
            SecurityMode::Wpa2Personal => Self::Wpa2Personal,
            SecurityMode::WpaWpa2Personal => Self::WpaWpa2Personal,
        }
    }
}

impl From<StoredSecurity> for SecurityMode {
    fn from(security: StoredSecurity) -> Self {
        match security {
            StoredSecurity::Wpa2Personal => Self::Wpa2Personal,
            StoredSecurity::WpaWpa2Personal => Self::WpaWpa2Personal,
        }
    }
}

#[derive(Debug, Eq, PartialEq)]
pub struct Decoded {
    pub vehicle: RememberedVehicle,
    pub network_unreadable: bool,
}

impl RememberedVehicle {
    /// # Errors
    /// Returns an error when the record cannot be written as text.
    pub fn encode(&self) -> Result<String, EncodeError> {
        let network = self
            .network
            .as_ref()
            .map(stored_network)
            .map(toml::Value::try_from)
            .transpose()
            .map_err(EncodeError)?;
        let stored = StoredVehicle {
            address: self.vehicle.address.as_str().to_owned(),
            name: self
                .vehicle
                .name
                .as_ref()
                .map(|name| name.as_str().to_owned()),
            short_links_in_a_row: self.short_links.in_a_row,
            link_unproven: self.short_links.link_unproven,
            requires_bluetooth_bootstrap: self.requires_bluetooth_bootstrap,
            remembered_wifi_refusals: self.remembered_wifi_refusals,
            trip: StoredTrip {
                ended_on_vehicle: self.trip.ended_on_vehicle,
                needs_person: self.trip.needs_person,
            },
            network,
        };
        toml::to_string(&stored).map_err(EncodeError)
    }

    /// # Errors
    /// Returns an error when the text is no remembered vehicle or its Bluetooth address is invalid.
    pub fn decode(text: &str) -> Result<Decoded, DecodeError> {
        let stored: StoredVehicle = toml::from_str(text).map_err(|_| DecodeError::Unreadable)?;
        let address = BluetoothAddress::new(stored.address).map_err(|_| DecodeError::Address)?;
        let network = stored
            .network
            .map(|network| network.try_into().ok().and_then(vehicle_network));
        let vehicle = Self {
            vehicle: PairedVehicle {
                name: stored.name.and_then(VehicleName::new),
                address,
            },
            network: network.clone().flatten(),
            short_links: ShortLinks {
                in_a_row: stored.short_links_in_a_row,
                link_unproven: stored.link_unproven,
            },
            trip: Trip {
                ended_on_vehicle: stored.trip.ended_on_vehicle,
                needs_person: stored.trip.needs_person,
                stopped_by_user: false,
            },
            requires_bluetooth_bootstrap: stored.requires_bluetooth_bootstrap,
            remembered_wifi_refusals: stored.remembered_wifi_refusals,
        };
        Ok(Decoded {
            vehicle,
            network_unreadable: network.is_some_and(|network| network.is_none()),
        })
    }
}

fn stored_network(network: &VehicleNetwork) -> StoredNetwork {
    let access_point = network.access_point();
    let endpoint = network.endpoint().socket_addr();
    StoredNetwork {
        ssid: access_point.ssid().to_owned(),
        passphrase: access_point.passphrase().as_str().to_owned(),
        bssid: access_point.bssid().map(|bssid| bssid.as_str().to_owned()),
        security: access_point.security().into(),
        endpoint_address: endpoint.ip().to_string(),
        endpoint_port: endpoint.port(),
        frequency_mhz: network.frequency().map(Frequency::megahertz),
    }
}

fn vehicle_network(stored: StoredNetwork) -> Option<VehicleNetwork> {
    let access_point = AccessPoint::new(
        stored.ssid,
        stored.passphrase,
        stored.bssid,
        stored.security.into(),
    )?;
    let endpoint = ProjectionAddress::new(&stored.endpoint_address, stored.endpoint_port).ok()?;
    Some(VehicleNetwork::new(
        access_point,
        endpoint,
        stored.frequency_mhz.map(Frequency::new),
    ))
}

#[derive(Debug)]
pub struct EncodeError(toml::ser::Error);

impl Display for EncodeError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("the remembered vehicle cannot be written as text")
    }
}

impl StdError for EncodeError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        Some(&self.0)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DecodeError {
    Unreadable,
    Address,
}

impl Display for DecodeError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Unreadable => "the remembered vehicle is unreadable",
            Self::Address => "the Bluetooth address of the remembered vehicle is invalid",
        })
    }
}

impl StdError for DecodeError {}
