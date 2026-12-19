// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::HashMap;
use std::ops::Add;
use std::time::Duration;

use librehup_aosp_wireless::{AudioProfile, ProfileState};
use librehup_usb_transport::UsbCable;
use librehup_vehicle_memory::{BluetoothAddress, PairedVehicle, RememberedVehicle};
use librehup_wireless_wait::{
    Audio, ConnectedAudioProfiles, DisplayedAge, IdleReason, LastAttempt, Link, LiveStatus,
    RadioState, RememberedVehicleStatus, Surroundings, VehiclePresence, VehicleWait, WaitActivity,
    WaitInput, WaitShown, WifiStatus,
};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) struct BootInstant(Duration);

impl BootInstant {
    pub(crate) const fn from_boot_duration(since_boot: Duration) -> Self {
        Self(since_boot)
    }

    pub(crate) const fn saturating_duration_since(self, earlier: Self) -> Duration {
        self.0.saturating_sub(earlier.0)
    }
}

impl Add<Duration> for BootInstant {
    type Output = Self;

    fn add(self, rhs: Duration) -> Self::Output {
        Self(self.0.saturating_add(rhs))
    }
}

#[derive(Clone, Copy, Debug)]
struct LinkTiming {
    changed_at: Option<BootInstant>,
    last_down_at: Option<BootInstant>,
    reconnected_after_drop: Option<Duration>,
}

#[derive(Default)]
pub(crate) struct VehicleWaitState {
    wait: Option<VehicleWait>,
    usb: UsbCable,
    bluetooth: RadioState,
    wifi: RadioState,
    links: HashMap<BluetoothAddress, Link>,
    link_timing: HashMap<BluetoothAddress, LinkTiming>,
    audio: HashMap<(BluetoothAddress, AudioProfile), ProfileState>,
    stopped_at: Option<BootInstant>,
    first_start_refusal_at: Option<BootInstant>,
    last_attempt_at: Option<(u64, BootInstant)>,
    published: Option<(PairedVehicle, Option<WaitShown>)>,
    published_status: Option<LiveStatus>,
    next_refresh_at: Option<BootInstant>,
}

impl VehicleWaitState {
    pub(crate) const fn wait(&self) -> Option<&VehicleWait> {
        self.wait.as_ref()
    }

    pub(crate) const fn wait_mut(&mut self) -> Option<&mut VehicleWait> {
        self.wait.as_mut()
    }

    pub(crate) fn seed_remembered(&mut self, vehicle: RememberedVehicle) {
        let surroundings = self.surroundings_for(&vehicle.vehicle().address);
        self.wait = Some(VehicleWait::new(vehicle, surroundings));
    }

    pub(crate) const fn set_usb(&mut self, usb: UsbCable) {
        self.usb = usb;
    }

    pub(crate) const fn record_bluetooth_on(&mut self) {
        self.bluetooth = RadioState::On;
    }

    pub(crate) const fn record_wifi_on(&mut self) {
        self.wifi = RadioState::On;
    }

    pub(crate) const fn record_wifi_off(&mut self) {
        self.wifi = RadioState::Off;
    }

    pub(crate) const fn record_stopped_at(&mut self, at: Option<BootInstant>) {
        self.stopped_at = at;
    }

    pub(crate) fn record_link(
        &mut self,
        vehicle: BluetoothAddress,
        link: Link,
        at: Option<BootInstant>,
    ) {
        if link.vehicle_is_near() {
            self.bluetooth = RadioState::On;
        }
        let previous = self.links.get(&vehicle).copied();
        *self.links.entry(vehicle.clone()).or_insert(link) = link;
        match link {
            Link::Up | Link::Working => {
                let existing = self.link_timing.get(&vehicle).copied();
                let next = if let Some(down_at) = existing.and_then(|timing| timing.last_down_at) {
                    LinkTiming {
                        changed_at: at,
                        last_down_at: None,
                        reconnected_after_drop: at
                            .map(|now| whole_seconds(now.saturating_duration_since(down_at))),
                    }
                } else if previous.is_some_and(Link::vehicle_is_near) {
                    existing.unwrap_or(LinkTiming {
                        changed_at: at,
                        last_down_at: None,
                        reconnected_after_drop: None,
                    })
                } else {
                    LinkTiming {
                        changed_at: at,
                        last_down_at: None,
                        reconnected_after_drop: None,
                    }
                };
                *self.link_timing.entry(vehicle).or_insert(next) = next;
            }
            Link::Down => {
                let down = LinkTiming {
                    changed_at: at,
                    last_down_at: at,
                    reconnected_after_drop: None,
                };
                *self.link_timing.entry(vehicle).or_insert(down) = down;
            }
            Link::Unknown => {}
        }
    }

    pub(crate) fn record_link_down(&mut self, vehicle: &BluetoothAddress, at: Option<BootInstant>) {
        self.record_link(vehicle.clone(), Link::Down, at);
        self.audio.retain(|(known, _), _| known != vehicle);
    }

    pub(crate) fn record_bluetooth_off(&mut self) {
        self.bluetooth = RadioState::Off;
        self.links.clear();
        self.link_timing.clear();
        self.audio.clear();
    }

    pub(crate) fn record_audio(
        &mut self,
        vehicle: &BluetoothAddress,
        profile: AudioProfile,
        state: ProfileState,
        at: Option<BootInstant>,
    ) -> Audio {
        let key = (vehicle.clone(), profile);
        if state == ProfileState::Disconnected {
            self.audio.retain(|known, _| *known != key);
        } else {
            *self.audio.entry(key).or_insert(state) = state;
        }
        if state == ProfileState::Connected {
            self.record_link(vehicle.clone(), Link::Working, at);
        }
        self.audio_for(vehicle)
    }

    pub(crate) fn surroundings_for(&self, vehicle: &BluetoothAddress) -> Surroundings {
        Surroundings {
            link: self.links.get(vehicle).copied().unwrap_or(Link::Unknown),
            audio: self.audio_for(vehicle),
            audio_profiles: self.connected_audio_profiles(vehicle),
            usb: self.usb,
        }
    }

    pub(crate) fn prepare_connect_tap(&mut self, vehicle: PairedVehicle) -> WaitInput {
        self.published = None;
        let surroundings = self.surroundings_for(&vehicle.address);
        if self.wait.is_none() {
            self.wait = Some(VehicleWait::new(
                RememberedVehicle::new(vehicle.clone()),
                surroundings,
            ));
        }
        WaitInput::ConnectTap {
            vehicle,
            link: surroundings.link,
            audio: surroundings.audio,
            audio_profiles: surroundings.audio_profiles,
        }
    }

    pub(crate) fn take_wait_shown(&mut self) -> Option<(PairedVehicle, Option<WaitShown>)> {
        let wait = self.wait.as_ref()?;
        let shown = (wait.memory().vehicle().clone(), wait.shown());
        if self.published.as_ref() == Some(&shown) {
            return None;
        }
        self.published = Some(shown.clone());
        Some(shown)
    }

    pub(crate) fn take_live_status_at(&mut self, now: Option<BootInstant>) -> Option<LiveStatus> {
        let status = self.live_status_at(now);
        self.next_refresh_at = now.and_then(|at| self.next_refresh_instant(at));
        if self.published_status.as_ref() == Some(&status) {
            return None;
        }
        self.published_status = Some(status.clone());
        Some(status)
    }

    pub(crate) fn take_due_live_status_at(
        &mut self,
        now: Option<BootInstant>,
    ) -> Option<LiveStatus> {
        let at = now?;
        let due = self.next_refresh_at.is_some_and(|deadline| at >= deadline);
        if due {
            self.take_live_status_at(Some(at))
        } else {
            None
        }
    }

    pub(crate) fn next_refresh_delay(&self, now: BootInstant) -> Option<Duration> {
        let computed = self.next_refresh_instant(now)?;
        let deadline = match self.next_refresh_at {
            Some(stored) if stored < computed => stored,
            _ => computed,
        };
        Some(deadline.saturating_duration_since(now))
    }

    fn next_refresh_instant(&self, now: BootInstant) -> Option<BootInstant> {
        let wait = self.wait.as_ref()?;
        let summary = wait.summary();
        if matches!(summary.activity, WaitActivity::Projecting) {
            return None;
        }
        let link_age = self
            .link_timing
            .get(&wait.memory().vehicle().address)
            .and_then(|entry| entry.changed_at)
            .map(|since| now.saturating_duration_since(since));
        let stopped_age = matches!(summary.activity, WaitActivity::StoppedByUser)
            .then_some(self.stopped_at)
            .flatten()
            .map(|since| now.saturating_duration_since(since));
        let refusal_age = summary
            .shows_start_refusals()
            .then_some(self.first_start_refusal_at)
            .flatten()
            .map(|since| now.saturating_duration_since(since));
        let attempt_age = summary
            .last_attempt
            .and_then(|_| self.last_attempt_at.map(|(_, at)| at))
            .map(|since| now.saturating_duration_since(since));
        [link_age, stopped_age, refusal_age, attempt_age]
            .into_iter()
            .flatten()
            .map(|elapsed| now + DisplayedAge::next_change_delay(elapsed))
            .min()
    }

    pub(crate) fn live_status_at(&mut self, now: Option<BootInstant>) -> LiveStatus {
        let Some(wait) = self.wait.as_ref() else {
            self.stopped_at = None;
            self.first_start_refusal_at = None;
            self.last_attempt_at = None;
            let other_connected = self.links.values().copied().any(Link::vehicle_is_near);
            let vehicle = if other_connected {
                VehiclePresence::NoneRememberedOtherConnected
            } else {
                VehiclePresence::NoneRemembered
            };
            let reason = match (self.bluetooth, self.usb) {
                (_, UsbCable::Vehicle(approval)) => IdleReason::UsbReady(approval),
                (RadioState::Off, _) => IdleReason::BluetoothOff,
                _ => IdleReason::NoRememberedVehicle,
            };
            return LiveStatus {
                bluetooth: self.bluetooth,
                wifi: WifiStatus::from(self.wifi),
                vehicle,
                reason,
                last_attempt: None,
            };
        };

        let summary = wait.summary();
        let vehicle = wait.memory().vehicle().clone();
        if !matches!(summary.activity, WaitActivity::StoppedByUser) {
            self.stopped_at = None;
        }
        if summary.start_refusals > 0 {
            if self.first_start_refusal_at.is_none() {
                self.first_start_refusal_at = now;
            }
        } else {
            self.first_start_refusal_at = None;
        }
        let last_attempt = summary.last_attempt.map(|attempt| {
            let recorded = match self.last_attempt_at {
                Some((sequence, recorded)) if sequence == attempt.sequence => Some(recorded),
                _ => {
                    self.last_attempt_at = now.map(|at| (attempt.sequence, at));
                    now
                }
            };
            let ago = now
                .zip(recorded)
                .map(|(now, at)| whole_seconds(now.saturating_duration_since(at)));
            LastAttempt {
                path: attempt.path,
                stage: attempt.stage,
                outcome: attempt.outcome,
                ago,
            }
        });
        if last_attempt.is_none() {
            self.last_attempt_at = None;
        }

        let timing = self.link_timing.get(&vehicle.address).copied();
        let link_age = now
            .zip(timing.and_then(|entry| entry.changed_at))
            .map(|(now, at)| whole_seconds(now.saturating_duration_since(at)));
        let reconnected_after_drop = timing.and_then(|entry| entry.reconnected_after_drop);
        let stopped_since = matches!(summary.activity, WaitActivity::StoppedByUser)
            .then(|| {
                now.zip(self.stopped_at)
                    .map(|(now, at)| whole_seconds(now.saturating_duration_since(at)))
            })
            .flatten();
        let refusals_since = now
            .zip(self.first_start_refusal_at)
            .map(|(now, at)| whole_seconds(now.saturating_duration_since(at)));
        let audio_profiles = self.connected_audio_profiles(&vehicle.address);
        let wifi = if summary.wifi_joined {
            WifiStatus::VehicleJoined
        } else {
            WifiStatus::from(self.wifi)
        };
        let reason = summary.idle_reason(
            self.bluetooth,
            self.wifi,
            link_age,
            stopped_since,
            refusals_since,
        );
        LiveStatus {
            bluetooth: self.bluetooth,
            wifi,
            vehicle: VehiclePresence::Remembered(RememberedVehicleStatus {
                vehicle,
                link: summary.link,
                link_age,
                reconnected_after_drop,
                audio_profiles,
                listen_active: summary.listen_active,
            }),
            reason,
            last_attempt,
        }
    }

    fn connected_audio_profiles(&self, vehicle: &BluetoothAddress) -> ConnectedAudioProfiles {
        let mut profiles = ConnectedAudioProfiles::default();
        for ((known, profile), state) in &self.audio {
            if known == vehicle && *state == ProfileState::Connected {
                match profile {
                    AudioProfile::HandsFree => profiles.hands_free = true,
                    AudioProfile::Media => profiles.media = true,
                }
            }
        }
        profiles
    }

    fn audio_for(&self, vehicle: &BluetoothAddress) -> Audio {
        let changing = self
            .audio
            .iter()
            .any(|((known, _), state)| known == vehicle && state.is_changing());
        if changing {
            Audio::Changing
        } else {
            Audio::Settled
        }
    }
}

const fn whole_seconds(duration: Duration) -> Duration {
    Duration::from_secs(duration.as_secs())
}

#[cfg(test)]
mod tests;
