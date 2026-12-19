// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_aap_bootstrap::{AccessPoint, Frequency};

use crate::ProjectionAddress;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VehicleNetwork {
    access_point: AccessPoint,
    endpoint: ProjectionAddress,
    frequency: Option<Frequency>,
}

impl VehicleNetwork {
    #[must_use]
    pub const fn new(
        access_point: AccessPoint,
        endpoint: ProjectionAddress,
        frequency: Option<Frequency>,
    ) -> Self {
        Self {
            access_point,
            endpoint,
            frequency,
        }
    }

    #[must_use]
    pub const fn access_point(&self) -> &AccessPoint {
        &self.access_point
    }

    #[must_use]
    pub const fn endpoint(&self) -> ProjectionAddress {
        self.endpoint
    }

    #[must_use]
    pub const fn frequency(&self) -> Option<Frequency> {
        self.frequency
    }
}
