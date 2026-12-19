// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use crate::BluetoothAddress;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PairedVehicle {
    pub name: Option<VehicleName>,
    pub address: BluetoothAddress,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VehicleName(String);

impl VehicleName {
    #[must_use]
    pub fn new(name: String) -> Option<Self> {
        (!name.trim().is_empty()).then_some(Self(name))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
