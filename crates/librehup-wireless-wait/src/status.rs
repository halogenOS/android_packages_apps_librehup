// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use librehup_usb_transport::{UsbCable, VehicleApproval};
use librehup_vehicle_memory::PairedVehicle;
use librehup_wireless_transport::{FailureReason, WirelessStage};

use crate::{Hold, Link, WirelessPath};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DisplayedAge {
    Seconds(u64),
    Minutes(u64),
    HoursAndMinutes { hours: u64, minutes: u64 },
}

impl DisplayedAge {
    #[must_use]
    pub const fn of(elapsed: Duration) -> Self {
        const MINUTE_SECS: u64 = Duration::from_mins(1).as_secs();
        const HOUR_SECS: u64 = Duration::from_hours(1).as_secs();

        let total_seconds = elapsed.as_secs();
        if total_seconds < MINUTE_SECS {
            return Self::Seconds(total_seconds);
        }
        if total_seconds < HOUR_SECS {
            return Self::Minutes(total_seconds / MINUTE_SECS);
        }
        Self::HoursAndMinutes {
            hours: total_seconds / HOUR_SECS,
            minutes: (total_seconds % HOUR_SECS) / MINUTE_SECS,
        }
    }

    #[must_use]
    pub const fn next_change_delay(elapsed: Duration) -> Duration {
        const MINUTE_SECS: u64 = Duration::from_mins(1).as_secs();

        let total_seconds = elapsed.as_secs();
        let next_boundary_seconds = match Self::of(elapsed) {
            Self::Seconds(_) => total_seconds.saturating_add(1),
            Self::Minutes(_) | Self::HoursAndMinutes { .. } => (total_seconds / MINUTE_SECS)
                .saturating_add(1)
                .saturating_mul(MINUTE_SECS),
        };
        Duration::from_secs(next_boundary_seconds).saturating_sub(elapsed)
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum RadioState {
    #[default]
    Unknown,
    On,
    Off,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum WifiStatus {
    #[default]
    Unknown,
    Off,
    On,
    VehicleJoined,
}

impl From<RadioState> for WifiStatus {
    fn from(state: RadioState) -> Self {
        match state {
            RadioState::Unknown => Self::Unknown,
            RadioState::On => Self::On,
            RadioState::Off => Self::Off,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AudioProfile {
    HandsFree,
    Media,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ConnectedAudioProfiles {
    pub hands_free: bool,
    pub media: bool,
}

impl ConnectedAudioProfiles {
    #[must_use]
    pub const fn any(self) -> bool {
        self.hands_free || self.media
    }

    pub const fn connect(&mut self, profile: AudioProfile) -> bool {
        let slot = match profile {
            AudioProfile::HandsFree => &mut self.hands_free,
            AudioProfile::Media => &mut self.media,
        };
        let newly_connected = !*slot;
        *slot = true;
        newly_connected
    }

    pub const fn mark_connected(&mut self, profile: AudioProfile) {
        match profile {
            AudioProfile::HandsFree => self.hands_free = true,
            AudioProfile::Media => self.media = true,
        }
    }

    pub const fn disconnect(&mut self, profile: AudioProfile) -> bool {
        let slot = match profile {
            AudioProfile::HandsFree => &mut self.hands_free,
            AudioProfile::Media => &mut self.media,
        };
        let was_connected = *slot;
        *slot = false;
        was_connected
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RememberedVehicleStatus {
    pub vehicle: PairedVehicle,
    pub link: Link,
    pub link_age: Option<Duration>,
    pub reconnected_after_drop: Option<Duration>,
    pub audio_profiles: ConnectedAudioProfiles,
    pub listen_active: bool,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub enum VehiclePresence {
    #[default]
    NoneRemembered,
    NoneRememberedOtherConnected,
    Remembered(RememberedVehicleStatus),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AttemptOutcome {
    Connected,
    Stopped,
    ProjectionRefused,
    Failed(FailureReason),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AttemptSnapshot {
    pub path: WirelessPath,
    pub stage: Option<WirelessStage>,
    pub outcome: AttemptOutcome,
    pub sequence: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LastAttempt {
    pub path: WirelessPath,
    pub stage: Option<WirelessStage>,
    pub outcome: AttemptOutcome,
    pub ago: Option<Duration>,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum IdleReason {
    #[default]
    NoRememberedVehicle,
    BluetoothOff,
    WifiOff,
    VehicleOutOfRange {
        since: Option<Duration>,
    },
    StoppedByUser {
        since: Option<Duration>,
    },
    EndedOnVehicle,
    WaitingForVehicle {
        active_dial: bool,
        listening: bool,
    },
    Held(Hold),
    VehicleRefusingStart {
        count: u32,
        since: Option<Duration>,
    },
    NeedsUserAction(FailureReason),
    UsbReady(VehicleApproval),
    Connecting(WirelessStage),
    Projecting,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct LiveStatus {
    pub bluetooth: RadioState,
    pub wifi: WifiStatus,
    pub vehicle: VehiclePresence,
    pub reason: IdleReason,
    pub last_attempt: Option<LastAttempt>,
}

impl LiveStatus {
    pub const INITIAL: Self = Self {
        bluetooth: RadioState::Unknown,
        wifi: WifiStatus::Unknown,
        vehicle: VehiclePresence::NoneRemembered,
        reason: IdleReason::NoRememberedVehicle,
        last_attempt: None,
    };
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WaitActivity {
    Projecting,
    NeedsUserAction(FailureReason),
    StoppedByUser,
    EndedOnVehicle,
    WaitingOnOpenDial,
    Connecting(WirelessStage),
    Held(Hold),
    Idle,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WaitSummary {
    pub link: Link,
    pub usb: UsbCable,
    pub listen_active: bool,
    pub wifi_joined: bool,
    pub start_refusals: u32,
    pub activity: WaitActivity,
    pub last_attempt: Option<AttemptSnapshot>,
}

const REPEATED_START_REFUSALS: u32 = 2;

impl WaitSummary {
    #[must_use]
    pub const fn shows_start_refusals(&self) -> bool {
        (matches!(
            self.activity,
            WaitActivity::Connecting(WirelessStage::VehicleWifiStart)
        ) && self.start_refusals >= REPEATED_START_REFUSALS)
            || (matches!(self.activity, WaitActivity::Idle) && self.start_refusals > 0)
    }

    #[must_use]
    pub const fn idle_reason(
        &self,
        bluetooth: RadioState,
        wifi: RadioState,
        link_age: Option<Duration>,
        stopped_since: Option<Duration>,
        refusals_since: Option<Duration>,
    ) -> IdleReason {
        if matches!(self.activity, WaitActivity::Projecting) {
            return IdleReason::Projecting;
        }
        if matches!(bluetooth, RadioState::Off) {
            return IdleReason::BluetoothOff;
        }
        if let UsbCable::Vehicle(approval) = self.usb
            && !matches!(
                self.activity,
                WaitActivity::Connecting(_) | WaitActivity::WaitingOnOpenDial
            )
        {
            return IdleReason::UsbReady(approval);
        }
        if matches!(wifi, RadioState::Off) {
            return IdleReason::WifiOff;
        }
        match self.activity {
            WaitActivity::Projecting => IdleReason::Projecting,
            WaitActivity::NeedsUserAction(reason) => IdleReason::NeedsUserAction(reason),
            WaitActivity::StoppedByUser => IdleReason::StoppedByUser {
                since: stopped_since,
            },
            WaitActivity::EndedOnVehicle => IdleReason::EndedOnVehicle,
            WaitActivity::WaitingOnOpenDial
            | WaitActivity::Connecting(_)
            | WaitActivity::Held(_)
            | WaitActivity::Idle
                if matches!(self.link, Link::Down) =>
            {
                IdleReason::VehicleOutOfRange { since: link_age }
            }
            WaitActivity::Connecting(WirelessStage::VehicleWifiStart) | WaitActivity::Idle
                if self.shows_start_refusals() =>
            {
                IdleReason::VehicleRefusingStart {
                    count: self.start_refusals,
                    since: refusals_since,
                }
            }
            WaitActivity::Connecting(stage) => IdleReason::Connecting(stage),
            WaitActivity::WaitingOnOpenDial => IdleReason::WaitingForVehicle {
                active_dial: true,
                listening: self.listen_active,
            },
            WaitActivity::Held(hold) => IdleReason::Held(hold),
            WaitActivity::Idle if self.link.vehicle_is_near() || self.listen_active => {
                IdleReason::WaitingForVehicle {
                    active_dial: false,
                    listening: self.listen_active,
                }
            }
            WaitActivity::Idle => IdleReason::VehicleOutOfRange { since: link_age },
        }
    }
}
