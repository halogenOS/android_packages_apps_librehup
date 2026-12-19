// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::iter;

use librehup_vehicle_memory::{RememberedVehicle, VehicleNetwork};
use librehup_wireless_transport::{FailureReason, WirelessStage};

use crate::{Audio, Link, Surroundings};

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum WirelessPath {
    Listen,
    RememberedWifi,
    Dial,
}

impl WirelessPath {
    pub const START_ORDER: [Self; 3] = [Self::Listen, Self::RememberedWifi, Self::Dial];

    #[must_use]
    pub const fn uses_bluetooth(self) -> bool {
        match self {
            Self::Listen | Self::Dial => true,
            Self::RememberedWifi => false,
        }
    }

    pub(crate) const fn dials_out(self) -> bool {
        match self {
            Self::RememberedWifi | Self::Dial => true,
            Self::Listen => false,
        }
    }

    pub(crate) fn left_unanswered(
        self,
        reached: Option<WirelessStage>,
        result: &PathResult,
    ) -> bool {
        match (self, result) {
            (Self::Dial, PathResult::Failed(_) | PathResult::ProjectionRefused)
            | (Self::RememberedWifi, PathResult::ProjectionRefused) => true,
            (Self::RememberedWifi, PathResult::Failed(FailureReason::ConnectionFailed)) => {
                reached == Some(WirelessStage::Projection)
            }
            (Self::Listen | Self::RememberedWifi | Self::Dial, _) => false,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Hold {
    DialsPaused,
    UsbAttached,
    ShortLinks,
    AudioChanging,
    LinkNotEncrypted,
}

pub(crate) struct HoldFacts<'a> {
    pub memory: &'a RememberedVehicle,
    pub surroundings: Surroundings,
    pub remembered_wifi_running: bool,
    pub first_dial_awaits_encryption: bool,
    pub connect_tapped: bool,
}

impl Hold {
    const MOST_URGENT: Self = Self::DialsPaused;

    const fn less_urgent(self) -> Option<Self> {
        match self {
            Self::DialsPaused => Some(Self::UsbAttached),
            Self::UsbAttached => Some(Self::ShortLinks),
            Self::ShortLinks => Some(Self::AudioChanging),
            Self::AudioChanging => Some(Self::LinkNotEncrypted),
            Self::LinkNotEncrypted => None,
        }
    }

    const fn covers(self, path: WirelessPath) -> bool {
        match self {
            Self::DialsPaused | Self::UsbAttached => path.dials_out(),
            Self::ShortLinks | Self::AudioChanging | Self::LinkNotEncrypted => {
                matches!(path, WirelessPath::Dial)
            }
        }
    }

    fn applies(self, facts: &HoldFacts<'_>) -> bool {
        match self {
            Self::DialsPaused => facts.memory.trip().dials_paused(),
            Self::UsbAttached => {
                facts.surroundings.usb.may_carry_projection() && !facts.connect_tapped
            }
            Self::ShortLinks => {
                facts.memory.short_links().dial_gives_way() && facts.remembered_wifi_running
            }
            Self::AudioChanging => facts.surroundings.audio == Audio::Changing,
            Self::LinkNotEncrypted => {
                facts.first_dial_awaits_encryption && facts.surroundings.link == Link::Up
            }
        }
    }

    #[must_use]
    pub const fn clears_by_itself(self) -> bool {
        match self {
            Self::ShortLinks | Self::AudioChanging | Self::LinkNotEncrypted => true,
            Self::DialsPaused | Self::UsbAttached => false,
        }
    }

    pub(crate) fn on(path: WirelessPath, facts: &HoldFacts<'_>) -> Option<Self> {
        iter::successors(Some(Self::MOST_URGENT), |hold| hold.less_urgent())
            .find(|hold| hold.covers(path) && hold.applies(facts))
    }

    pub(crate) fn holds_back(self, path: WirelessPath, facts: &HoldFacts<'_>) -> bool {
        self.covers(path) && self.applies(facts)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PathResult {
    Connected(VehicleNetwork),
    Stopped,
    ProjectionRefused,
    Failed(FailureReason),
}

impl PathResult {
    #[must_use]
    pub const fn failure_reason(&self) -> Option<FailureReason> {
        match self {
            Self::Failed(reason) => Some(*reason),
            Self::ProjectionRefused => Some(FailureReason::ConnectionFailed),
            Self::Connected(_) | Self::Stopped => None,
        }
    }
}
