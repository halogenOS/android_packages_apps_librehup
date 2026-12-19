// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use crate::{PairedVehicle, Trip, TripEvent, VehicleNetwork};

const DIAL_GIVES_WAY_AFTER: u32 = 3;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ShortLinks {
    pub(crate) in_a_row: u32,
    pub(crate) link_unproven: bool,
}

impl ShortLinks {
    #[must_use]
    pub const fn in_a_row(self) -> u32 {
        self.in_a_row
    }

    #[must_use]
    pub const fn dial_gives_way(self) -> bool {
        self.in_a_row >= DIAL_GIVES_WAY_AFTER
    }

    const fn after(self, event: TripEvent) -> Self {
        match event {
            TripEvent::LinkUp => Self {
                link_unproven: true,
                ..self
            },
            TripEvent::LinkCarried => Self {
                in_a_row: 0,
                link_unproven: false,
            },
            TripEvent::LinkDown if self.link_unproven => Self {
                in_a_row: self.in_a_row.saturating_add(1),
                link_unproven: false,
            },
            TripEvent::LinkDown
            | TripEvent::EndedOnVehicle
            | TripEvent::NeedsPerson
            | TripEvent::StoppedByUser
            | TripEvent::PersonActed(_) => self,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RememberedVehicle {
    pub(crate) vehicle: PairedVehicle,
    pub(crate) network: Option<VehicleNetwork>,
    pub(crate) short_links: ShortLinks,
    pub(crate) trip: Trip,
    pub(crate) requires_bluetooth_bootstrap: bool,
    pub(crate) remembered_wifi_refusals: u32,
}

impl RememberedVehicle {
    #[must_use]
    pub fn new(vehicle: PairedVehicle) -> Self {
        Self {
            vehicle,
            network: None,
            short_links: ShortLinks::default(),
            trip: Trip::default(),
            requires_bluetooth_bootstrap: false,
            remembered_wifi_refusals: 0,
        }
    }

    #[must_use]
    pub fn connected(
        vehicle: PairedVehicle,
        network: VehicleNetwork,
        previous: Option<&Self>,
    ) -> Self {
        let same = previous.filter(|previous| previous.vehicle.address == vehicle.address);
        let short_links = same.map_or_else(ShortLinks::default, |previous| previous.short_links);
        let requires_bluetooth_bootstrap =
            same.is_some_and(|previous| previous.requires_bluetooth_bootstrap);
        let remembered_wifi_refusals = same.map_or(0, |previous| previous.remembered_wifi_refusals);
        Self {
            vehicle,
            network: Some(network),
            short_links,
            trip: Trip::default(),
            requires_bluetooth_bootstrap,
            remembered_wifi_refusals,
        }
    }

    #[must_use]
    pub const fn vehicle(&self) -> &PairedVehicle {
        &self.vehicle
    }

    #[must_use]
    pub const fn network(&self) -> Option<&VehicleNetwork> {
        self.network.as_ref()
    }

    #[must_use]
    pub const fn short_links(&self) -> ShortLinks {
        self.short_links
    }

    #[must_use]
    pub const fn trip(&self) -> Trip {
        self.trip
    }

    #[must_use]
    pub const fn requires_bluetooth_bootstrap(&self) -> bool {
        self.requires_bluetooth_bootstrap
    }

    #[must_use]
    pub const fn remembered_wifi_refusals(&self) -> u32 {
        self.remembered_wifi_refusals
    }

    #[must_use]
    pub fn requiring_bluetooth_bootstrap(&self, required: bool) -> Self {
        Self {
            requires_bluetooth_bootstrap: required,
            remembered_wifi_refusals: if required {
                self.remembered_wifi_refusals
            } else {
                0
            },
            ..self.clone()
        }
    }

    #[must_use]
    pub fn with_remembered_wifi_refusals(&self, refusals: u32) -> Self {
        Self {
            remembered_wifi_refusals: refusals,
            ..self.clone()
        }
    }

    #[must_use]
    pub fn clear_user_stop(&self) -> Self {
        Self {
            trip: self.trip.clear_user_stop(),
            ..self.clone()
        }
    }

    #[must_use]
    pub fn after(&self, event: TripEvent) -> Self {
        Self {
            vehicle: self.vehicle.clone(),
            network: self.network.clone(),
            short_links: self.short_links.after(event),
            trip: self.trip.after(event),
            requires_bluetooth_bootstrap: self.requires_bluetooth_bootstrap,
            remembered_wifi_refusals: self.remembered_wifi_refusals,
        }
    }
}
