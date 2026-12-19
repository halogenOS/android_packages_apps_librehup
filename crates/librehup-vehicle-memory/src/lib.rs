// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

mod address;
mod network;
mod paired;
mod remembered;
mod stored;
mod trip;

pub use address::{
    AddressError, BluetoothAddress, EndpointError, MaskedAddress, ProjectionAddress,
};
pub use network::VehicleNetwork;
pub use paired::{PairedVehicle, VehicleName};
pub use remembered::{RememberedVehicle, ShortLinks};
pub use stored::{DecodeError, Decoded, EncodeError};
pub use trip::{PersonAct, Trip, TripEvent};
