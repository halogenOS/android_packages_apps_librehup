// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_vehicle_data::{FuelLevel, Position, Speed, VehicleData};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VehicleHardwareData {
    pub speed: Option<Speed>,
    pub fuel: Option<FuelLevel>,
    pub position: Option<Position>,
}

impl VehicleHardwareData {
    #[must_use]
    pub fn of(data: &VehicleData) -> Self {
        Self {
            speed: data.speed,
            fuel: data.fuel,
            position: data.position,
        }
    }

    #[must_use]
    pub fn meters_per_second(&self) -> Option<f64> {
        self.speed.map(Speed::meters_per_second)
    }
}
