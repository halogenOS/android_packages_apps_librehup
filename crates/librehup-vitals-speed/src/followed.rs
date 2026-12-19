// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_vehicle_data::{Sensor, SensorAvailability, SensorValues, VehicleMessage};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SensorSwitch {
    On,
    Off,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FilterRun {
    Continued,
    StartedAgain,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Followed {
    pub switch: Option<SensorSwitch>,
    pub filter: FilterRun,
}

impl SensorSwitch {
    pub(crate) const fn asked_by(message: &VehicleMessage) -> Option<Self> {
        match message {
            VehicleMessage::Values(SensorValues::Speed { .. }) => Some(Self::On),
            VehicleMessage::Availability {
                sensor: Sensor::Speed,
                availability: SensorAvailability::FailedForNow | SensorAvailability::FailedForGood,
            } => Some(Self::Off),
            VehicleMessage::Values(_) | VehicleMessage::Availability { .. } => None,
        }
    }
}
