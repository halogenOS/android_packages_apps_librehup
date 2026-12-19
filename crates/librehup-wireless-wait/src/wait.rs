// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_usb_transport::UsbCable;
use librehup_vehicle_memory::{
    BluetoothAddress, PairedVehicle, PersonAct, RememberedVehicle, TripEvent,
};
use librehup_wireless_transport::{FailureReason, WirelessStage};

use crate::path::HoldFacts;
use crate::{
    AttemptOutcome, AttemptSnapshot, Audio, AudioProfile, ConnectedAudioProfiles, Hold, Link,
    PathResult, Surroundings, WaitActivity, WaitSummary, WirelessPath,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProjectionEnd {
    ByPersonOnVehicle,
    Lost,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WaitRefusal {
    NearbyDevicesNotAllowed,
    AnotherConnectionActive,
    BackgroundStartNotAllowed,
    ServiceNotStarted,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum WaitInput {
    Link {
        vehicle: BluetoothAddress,
        link: Link,
    },
    AudioProfileConnected {
        vehicle: BluetoothAddress,
        profile: AudioProfile,
    },
    AudioProfileDisconnected {
        vehicle: BluetoothAddress,
        profile: AudioProfile,
    },
    AudioProfilePresent {
        vehicle: BluetoothAddress,
        profile: AudioProfile,
    },
    Audio {
        vehicle: BluetoothAddress,
        audio: Audio,
    },
    WifiOn,
    WifiOff,
    Usb(UsbCable),
    ConnectTap {
        vehicle: PairedVehicle,
        link: Link,
        audio: Audio,
        audio_profiles: ConnectedAudioProfiles,
    },
    AppOpened,
    BluetoothOn,
    BluetoothOff,
    Stage {
        path: WirelessPath,
        stage: WirelessStage,
    },
    BootstrapHeard(WirelessPath),
    WifiStartRefused(WirelessPath),
    WifiStartAnswered(WirelessPath),
    Answered(WirelessPath),
    PathEnded {
        path: WirelessPath,
        result: PathResult,
    },
    ProjectionEnded(ProjectionEnd),
    Refused(WaitRefusal),
    Stop,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WaitEnd {
    VehicleGone,
    BluetoothOff,
    StoppedByUser,
    NeedsPerson(FailureReason),
    Failed(FailureReason),
    Refused(WaitRefusal),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum StopMode {
    Normal,
    HandoverWifi {
        claimant: WirelessPath,
        vehicle: BluetoothAddress,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum WaitAction {
    Start(WirelessPath),
    Stop { path: WirelessPath, mode: StopMode },
    CloseListenServer,
    Grant(WirelessPath),
    Held { path: WirelessPath, hold: Hold },
    Remember(TripEvent),
    Connected(WirelessPath),
    End(WaitEnd),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WaitShown {
    Listening,
    ListeningAfterFailure {
        reason: FailureReason,
        stage: Option<WirelessStage>,
    },
    Connecting(WirelessStage),
    Projecting,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum AfterStop {
    Idle,
    Restart,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Run {
    Idle,
    Wanted {
        held: Option<Hold>,
    },
    Running {
        stage: Option<WirelessStage>,
        heard: bool,
    },
    Owns,
    Stopping {
        restart: bool,
    },
    AwaitsSighting,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Owner {
    path: WirelessPath,
    stage: Option<WirelessStage>,
    granted: bool,
    ending: Option<WaitEnd>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Phase {
    Resting,
    Searching,
    Owned(Owner),
    Projecting { ending: Option<WaitEnd> },
}

struct Paths {
    listen: Run,
    remembered_wifi: Run,
    dial: Run,
}

impl Paths {
    const fn get(&self, path: WirelessPath) -> Run {
        match path {
            WirelessPath::Listen => self.listen,
            WirelessPath::RememberedWifi => self.remembered_wifi,
            WirelessPath::Dial => self.dial,
        }
    }

    const fn set(&mut self, path: WirelessPath, run: Run) {
        match path {
            WirelessPath::Listen => self.listen = run,
            WirelessPath::RememberedWifi => self.remembered_wifi = run,
            WirelessPath::Dial => self.dial = run,
        }
    }

    fn any_stopping(&self) -> bool {
        WirelessPath::START_ORDER
            .into_iter()
            .any(|path| matches!(self.get(path), Run::Stopping { .. }))
    }

    fn any_active(&self) -> bool {
        WirelessPath::START_ORDER
            .into_iter()
            .any(|path| match self.get(path) {
                Run::Running { .. } | Run::Stopping { .. } | Run::Owns => true,
                Run::Wanted { held } => held.is_none_or(Hold::clears_by_itself),
                Run::Idle | Run::AwaitsSighting => false,
            })
    }

    fn has_active_dial(&self) -> bool {
        [WirelessPath::RememberedWifi, WirelessPath::Dial]
            .into_iter()
            .any(|path| {
                matches!(
                    self.get(path),
                    Run::Running { .. } | Run::Wanted { .. } | Run::Stopping { restart: true }
                )
            })
    }

    const fn listen_connecting_stage(&self) -> Option<WirelessStage> {
        match self.listen {
            Run::Running {
                stage: Some(stage), ..
            } if !matches!(stage, WirelessStage::Bluetooth) => Some(stage),
            Run::Idle
            | Run::Wanted { .. }
            | Run::Running { .. }
            | Run::Owns
            | Run::Stopping { .. }
            | Run::AwaitsSighting => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct FailedAttempt {
    path: WirelessPath,
    reason: FailureReason,
    stage: Option<WirelessStage>,
}

impl FailedAttempt {
    fn priority(self) -> u8 {
        match self.path {
            WirelessPath::Listen
                if self
                    .stage
                    .is_some_and(|reached| reached != WirelessStage::Bluetooth) =>
            {
                3
            }
            WirelessPath::Dial => 2,
            WirelessPath::RememberedWifi => 1,
            WirelessPath::Listen => 0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum RememberedWifiOutcome {
    #[default]
    Untried,
    Unanswered,
    Refused,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum BluetoothPower {
    Off,
    On,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ListenServer {
    Closed,
    Open,
}

#[derive(Clone, Copy, Debug, Default)]
struct Search {
    dialed: bool,
    remembered_wifi: RememberedWifiOutcome,
    listen_failed: bool,
    attempt_failure: Option<FailedAttempt>,
    listening_failure: Option<FailedAttempt>,
}

const REFUSED_SEARCHES_FOR_BLUETOOTH_BOOTSTRAP: u32 = 2;

pub struct VehicleWait {
    memory: RememberedVehicle,
    surroundings: Surroundings,
    paths: Paths,
    phase: Phase,
    search: Search,
    encryption_followed: bool,
    profile_disconnected_during_dial: bool,
    connect_tapped: bool,
    bluetooth: BluetoothPower,
    listen_server: ListenServer,
    start_refusals: u32,
    needs_person_reason: Option<FailureReason>,
    last_attempt: Option<AttemptSnapshot>,
    attempt_sequence: u64,
}

impl VehicleWait {
    #[must_use]
    pub const fn new(memory: RememberedVehicle, surroundings: Surroundings) -> Self {
        Self {
            memory,
            surroundings,
            paths: Paths {
                listen: Run::Idle,
                remembered_wifi: Run::Idle,
                dial: Run::Idle,
            },
            phase: Phase::Resting,
            search: Search {
                dialed: false,
                remembered_wifi: RememberedWifiOutcome::Untried,
                listen_failed: false,
                attempt_failure: None,
                listening_failure: None,
            },
            encryption_followed: matches!(surroundings.link, Link::Down),
            profile_disconnected_during_dial: false,
            connect_tapped: false,
            bluetooth: if surroundings.link.vehicle_is_near() {
                BluetoothPower::On
            } else {
                BluetoothPower::Off
            },
            listen_server: ListenServer::Closed,
            start_refusals: 0,
            needs_person_reason: None,
            last_attempt: None,
            attempt_sequence: 0,
        }
    }

    #[must_use]
    pub const fn memory(&self) -> &RememberedVehicle {
        &self.memory
    }

    #[must_use]
    pub fn summary(&self) -> WaitSummary {
        let listen_active = matches!(
            self.paths.listen,
            Run::Running { .. } | Run::Owns | Run::Wanted { .. }
        );
        let wifi_joined = match self.phase {
            Phase::Projecting { .. } => true,
            Phase::Owned(owner) => owner.stage == Some(WirelessStage::Projection),
            Phase::Searching => WirelessPath::START_ORDER.into_iter().any(|path| {
                matches!(
                    self.paths.get(path),
                    Run::Running {
                        stage: Some(WirelessStage::Projection),
                        ..
                    }
                )
            }),
            Phase::Resting => false,
        };
        let active_dial_silent = self.phase == Phase::Searching
            && matches!(
                self.paths.dial,
                Run::Running {
                    stage: Some(WirelessStage::WifiDetails),
                    heard: false,
                }
            );
        let held = if self.phase == Phase::Searching {
            [WirelessPath::Dial, WirelessPath::RememberedWifi]
                .into_iter()
                .find_map(|path| match self.paths.get(path) {
                    Run::Wanted { held: Some(hold) } => Some(hold),
                    Run::Idle
                    | Run::Wanted { held: None }
                    | Run::Running { .. }
                    | Run::Owns
                    | Run::Stopping { .. }
                    | Run::AwaitsSighting => None,
                })
        } else {
            None
        };
        let active_connecting_stage = match self.phase {
            Phase::Owned(owner) => Some(owner.stage.unwrap_or(WirelessStage::Bluetooth)),
            Phase::Searching => [WirelessPath::RememberedWifi, WirelessPath::Dial]
                .into_iter()
                .filter_map(|path| match self.paths.get(path) {
                    Run::Running { stage, .. } => Some(stage.unwrap_or(WirelessStage::Bluetooth)),
                    Run::Idle
                    | Run::Wanted { .. }
                    | Run::Owns
                    | Run::Stopping { .. }
                    | Run::AwaitsSighting => None,
                })
                .chain(self.paths.listen_connecting_stage())
                .max_by_key(|stage| stage.step()),
            Phase::Resting | Phase::Projecting { .. } => None,
        };
        let needs_person = self.memory.trip().needs_person().then(|| {
            self.needs_person_reason
                .unwrap_or(FailureReason::ConnectionFailed)
        });
        let activity = if matches!(self.phase, Phase::Projecting { .. }) {
            WaitActivity::Projecting
        } else if let Some(reason) = needs_person {
            WaitActivity::NeedsUserAction(reason)
        } else if self.memory.trip().stopped_by_user() {
            WaitActivity::StoppedByUser
        } else if self.memory.trip().ended_on_vehicle() {
            WaitActivity::EndedOnVehicle
        } else if active_dial_silent {
            WaitActivity::WaitingOnOpenDial
        } else if let Some(stage) = active_connecting_stage {
            WaitActivity::Connecting(stage)
        } else if let Some(hold) = held {
            WaitActivity::Held(hold)
        } else {
            WaitActivity::Idle
        };
        WaitSummary {
            link: self.surroundings.link,
            usb: self.surroundings.usb,
            listen_active,
            wifi_joined,
            start_refusals: self.start_refusals,
            activity,
            last_attempt: self.last_attempt,
        }
    }

    #[must_use]
    pub fn shown(&self) -> Option<WaitShown> {
        match self.phase {
            Phase::Resting => None,
            Phase::Projecting { .. } => Some(WaitShown::Projecting),
            Phase::Owned(owner) => Some(WaitShown::Connecting(
                owner.stage.unwrap_or(WirelessStage::Bluetooth),
            )),
            Phase::Searching => Some(self.shown_while_searching()),
        }
    }

    fn shown_while_searching(&self) -> WaitShown {
        let furthest = [WirelessPath::RememberedWifi, WirelessPath::Dial]
            .into_iter()
            .filter_map(|path| match self.paths.get(path) {
                Run::Running { stage, .. } => Some(stage.unwrap_or(WirelessStage::Bluetooth)),
                Run::Idle
                | Run::Wanted { .. }
                | Run::Owns
                | Run::Stopping { .. }
                | Run::AwaitsSighting => None,
            })
            .chain(self.paths.listen_connecting_stage())
            .max_by_key(|stage| stage.step());
        if let Some(stage) = furthest {
            return WaitShown::Connecting(stage);
        }
        let dial_pending = matches!(
            self.paths.dial,
            Run::Wanted { .. } | Run::Stopping { restart: true }
        );
        let paused_for_person = Hold::on(WirelessPath::Dial, &self.hold_facts())
            .is_some_and(|hold| !hold.clears_by_itself());
        if dial_pending && !paused_for_person {
            WaitShown::Connecting(WirelessStage::Bluetooth)
        } else if let Some(failure) = self.search.listening_failure {
            WaitShown::ListeningAfterFailure {
                reason: failure.reason,
                stage: failure.stage,
            }
        } else {
            WaitShown::Listening
        }
    }

    pub fn apply(&mut self, input: WaitInput) -> Vec<WaitAction> {
        let mut actions = Vec::new();
        match input {
            WaitInput::Link { vehicle, link } if self.is_remembered(&vehicle) => {
                self.link_changed(link, false, &mut actions);
            }
            WaitInput::AudioProfileConnected { vehicle, profile }
                if self.is_remembered(&vehicle) =>
            {
                let newly_connected = self.surroundings.audio_profiles.connect(profile);
                self.link_changed(Link::Working, newly_connected, &mut actions);
            }
            WaitInput::AudioProfileDisconnected { vehicle, profile }
                if self.is_remembered(&vehicle) =>
            {
                let was_connected = self.surroundings.audio_profiles.disconnect(profile);
                if was_connected && matches!(self.paths.dial, Run::Running { .. }) {
                    self.profile_disconnected_during_dial = true;
                }
            }
            WaitInput::AudioProfilePresent { vehicle, profile } if self.is_remembered(&vehicle) => {
                self.audio_profile_present(profile);
            }
            WaitInput::Audio { vehicle, audio } if self.is_remembered(&vehicle) => {
                self.surroundings.audio = audio;
            }
            WaitInput::Link { .. }
            | WaitInput::AudioProfileConnected { .. }
            | WaitInput::AudioProfileDisconnected { .. }
            | WaitInput::AudioProfilePresent { .. }
            | WaitInput::Audio { .. }
            | WaitInput::WifiOff => {}
            WaitInput::WifiOn => self.vehicle_sighted(&mut actions),
            WaitInput::BluetoothOn => self.bluetooth_on(),
            WaitInput::Usb(usb) => self.usb_changed(usb, &mut actions),
            WaitInput::ConnectTap {
                vehicle,
                link,
                audio,
                audio_profiles,
            } => self.connect_tapped(vehicle, link, audio, audio_profiles, &mut actions),
            WaitInput::AppOpened => self.app_opened(&mut actions),
            WaitInput::BluetoothOff => self.bluetooth_off(&mut actions),
            WaitInput::Stage { path, stage } => self.stage_started(path, stage),
            WaitInput::BootstrapHeard(path) => self.bootstrap_heard(path),
            WaitInput::WifiStartRefused(_) => {
                self.start_refusals = self.start_refusals.saturating_add(1);
            }
            WaitInput::WifiStartAnswered(_) => {
                self.start_refusals = 0;
            }
            WaitInput::Answered(path) => self.answered(path, &mut actions),
            WaitInput::PathEnded { path, result } => self.path_ended(path, result, &mut actions),
            WaitInput::ProjectionEnded(end) => self.projection_ended(end, &mut actions),
            WaitInput::Refused(refusal) => self.refused(refusal, &mut actions),
            WaitInput::Stop => self.stopped_by_user(&mut actions),
        }
        self.settle(&mut actions);
        actions
    }

    fn is_remembered(&self, vehicle: &BluetoothAddress) -> bool {
        self.memory.vehicle().address == *vehicle
    }

    fn enter_search(&mut self) {
        self.phase = Phase::Searching;
        self.search = Search::default();
        self.profile_disconnected_during_dial = false;
    }

    fn begin(&mut self) {
        self.enter_search();
        self.want_idle_paths();
    }

    fn link_changed(
        &mut self,
        link: Link,
        newly_connected_profile: bool,
        actions: &mut Vec<WaitAction>,
    ) {
        let previous = self.surroundings.link;
        let event = match link {
            Link::Unknown => return,
            Link::Up | Link::Working => TripEvent::LinkUp,
            Link::Down => TripEvent::LinkDown,
        };
        if link == Link::Down {
            self.encryption_followed = true;
            self.profile_disconnected_during_dial = false;
            self.surroundings.audio = Audio::Settled;
            self.surroundings.audio_profiles = ConnectedAudioProfiles::default();
            self.start_refusals = 0;
            self.needs_person_reason = None;
        }
        self.surroundings.link = link;
        if link.vehicle_is_near() {
            self.bluetooth = BluetoothPower::On;
            if previous == Link::Down && self.memory.trip().stopped_by_user() {
                self.memory = self.memory.after(TripEvent::LinkUp).clear_user_stop();
                actions.push(WaitAction::Remember(TripEvent::LinkUp));
            } else {
                self.remember(event, actions);
            }
            if previous == Link::Down
                || (newly_connected_profile && self.profile_disconnected_during_dial)
            {
                self.restart_dial_if(
                    |dial| {
                        dial == Run::Running {
                            stage: Some(WirelessStage::WifiDetails),
                            heard: false,
                        }
                    },
                    actions,
                );
            }
            self.vehicle_sighted(actions);
        } else {
            self.remember(event, actions);
            self.vehicle_left(actions);
        }
    }

    fn audio_profile_present(&mut self, profile: AudioProfile) {
        self.bluetooth = BluetoothPower::On;
        self.surroundings.link = Link::Working;
        self.surroundings.audio_profiles.mark_connected(profile);
        match self.phase {
            Phase::Resting => {
                self.enter_search();
                self.want(WirelessPath::Listen);
            }
            Phase::Searching => self.want(WirelessPath::Listen),
            Phase::Owned(_) | Phase::Projecting { .. } => {}
        }
    }

    fn vehicle_sighted(&mut self, actions: &mut Vec<WaitAction>) {
        match self.phase {
            Phase::Resting => {
                if self.surroundings.link.vehicle_is_near() {
                    self.begin();
                }
            }
            Phase::Searching => {
                self.give_way_to_held_dial(actions);
                self.want_idle_paths();
            }
            Phase::Owned(_) | Phase::Projecting { .. } => {}
        }
    }

    fn app_opened(&mut self, actions: &mut Vec<WaitAction>) {
        if self.memory.trip().stopped_by_user() && self.surroundings.link != Link::Down {
            if self.phase == Phase::Resting && self.surroundings.link.vehicle_is_near() {
                self.enter_search();
                self.want(WirelessPath::Listen);
            }
            return;
        }
        self.remember(TripEvent::PersonActed(PersonAct::AppOpened), actions);
        match self.phase {
            Phase::Resting if self.surroundings.link.vehicle_is_near() => self.begin(),
            Phase::Searching
                if !self.paths.has_active_dial()
                    && self.paths.listen_connecting_stage().is_none() =>
            {
                self.want_idle_paths();
            }
            Phase::Resting | Phase::Searching | Phase::Owned(_) | Phase::Projecting { .. } => {}
        }
    }

    fn give_way_to_held_dial(&mut self, actions: &mut Vec<WaitAction>) {
        if matches!(
            self.paths.remembered_wifi,
            Run::Running {
                stage: Some(WirelessStage::Projection),
                ..
            }
        ) && matches!(self.paths.dial, Run::Wanted { .. })
            && Hold::ShortLinks.holds_back(WirelessPath::Dial, &self.hold_facts())
        {
            self.search.remembered_wifi = RememberedWifiOutcome::Unanswered;
            let mode = StopMode::HandoverWifi {
                claimant: WirelessPath::Dial,
                vehicle: self.memory.vehicle().address.clone(),
            };
            self.stop(WirelessPath::RememberedWifi, AfterStop::Idle, mode, actions);
        }
    }

    fn restart_dial_if(
        &mut self,
        should_restart: impl FnOnce(Run) -> bool,
        actions: &mut Vec<WaitAction>,
    ) {
        if self.phase == Phase::Searching && should_restart(self.paths.dial) {
            self.stop(
                WirelessPath::Dial,
                AfterStop::Restart,
                StopMode::Normal,
                actions,
            );
        }
    }

    fn vehicle_left(&mut self, actions: &mut Vec<WaitAction>) {
        match self.phase {
            Phase::Searching | Phase::Owned(_) => {
                let end = if self.connect_tapped {
                    WaitEnd::Failed(FailureReason::ConnectionFailed)
                } else {
                    WaitEnd::VehicleGone
                };
                self.end(end, actions);
            }
            Phase::Resting | Phase::Projecting { .. } => {}
        }
    }

    fn stop_bluetooth_paths(&mut self, actions: &mut Vec<WaitAction>) {
        for path in WirelessPath::START_ORDER {
            if path.uses_bluetooth() {
                self.stop(path, AfterStop::Idle, StopMode::Normal, actions);
            }
        }
    }

    fn usb_changed(&mut self, usb: UsbCable, actions: &mut Vec<WaitAction>) {
        let before = std::mem::replace(&mut self.surroundings.usb, usb);
        if matches!(usb, UsbCable::Vehicle(_)) && !matches!(before, UsbCable::Vehicle(_)) {
            self.remember(TripEvent::PersonActed(PersonAct::UsbAttached), actions);
        }
        let facts = self.hold_facts();
        let covered: Vec<WirelessPath> = WirelessPath::START_ORDER
            .into_iter()
            .filter(|path| matches!(self.paths.get(*path), Run::Running { .. } | Run::Owns))
            .filter(|path| Hold::UsbAttached.holds_back(*path, &facts))
            .collect();
        for path in covered {
            self.stop(path, AfterStop::Restart, StopMode::Normal, actions);
        }
        if before.may_carry_projection() && !usb.may_carry_projection() {
            self.vehicle_sighted(actions);
        }
    }

    fn connect_tapped(
        &mut self,
        vehicle: PairedVehicle,
        link: Link,
        audio: Audio,
        audio_profiles: ConnectedAudioProfiles,
        actions: &mut Vec<WaitAction>,
    ) {
        if matches!(self.phase, Phase::Projecting { .. }) {
            return;
        }
        if !self.is_remembered(&vehicle.address) {
            self.memory = RememberedVehicle::new(vehicle);
            self.surroundings.link = link;
            if link.vehicle_is_near() {
                self.bluetooth = BluetoothPower::On;
            }
            self.encryption_followed = matches!(link, Link::Down);
            self.profile_disconnected_during_dial = false;
            self.surroundings.audio = audio;
            self.surroundings.audio_profiles = audio_profiles;
            self.last_attempt = None;
            self.stop_every_path(actions);
            self.phase = Phase::Resting;
        }
        self.start_refusals = 0;
        self.needs_person_reason = None;
        self.remember(TripEvent::PersonActed(PersonAct::ConnectTap), actions);
        self.connect_tapped = true;
        match self.phase {
            Phase::Resting => self.begin(),
            Phase::Searching => {
                self.search.attempt_failure = None;
                self.search.listening_failure = None;
                self.restart_dial_if(
                    |dial| {
                        matches!(
                            dial,
                            Run::Running {
                                stage: Some(WirelessStage::WifiDetails),
                                heard: false,
                            } | Run::Running {
                                stage: Some(WirelessStage::VehicleWifiStart),
                                ..
                            }
                        )
                    },
                    actions,
                );
                self.want_idle_paths();
            }
            Phase::Owned(owner) if owner.stage == Some(WirelessStage::VehicleWifiStart) => {
                self.search.attempt_failure = None;
                self.search.listening_failure = None;
                self.stop(owner.path, AfterStop::Restart, StopMode::Normal, actions);
            }
            Phase::Owned(_) | Phase::Projecting { .. } => {}
        }
    }

    fn bluetooth_on(&mut self) {
        self.bluetooth = BluetoothPower::On;
        match &mut self.phase {
            Phase::Resting | Phase::Searching => {}
            Phase::Owned(owner) => {
                if owner.ending == Some(WaitEnd::BluetoothOff) {
                    owner.ending = None;
                }
            }
            Phase::Projecting { ending } => {
                if *ending == Some(WaitEnd::BluetoothOff) {
                    *ending = None;
                }
            }
        }
        self.want(WirelessPath::Listen);
    }

    fn bluetooth_off(&mut self, actions: &mut Vec<WaitAction>) {
        self.bluetooth = BluetoothPower::Off;
        self.surroundings.link = Link::Down;
        self.profile_disconnected_during_dial = false;
        self.surroundings.audio = Audio::Settled;
        self.surroundings.audio_profiles = ConnectedAudioProfiles::default();
        self.start_refusals = 0;
        self.needs_person_reason = None;
        self.remember(TripEvent::LinkDown, actions);
        match &mut self.phase {
            Phase::Resting => {
                self.stop_every_path(actions);
                self.close_listen_server(actions);
            }
            Phase::Searching => self.end(WaitEnd::BluetoothOff, actions),
            Phase::Owned(owner) if owner.path.uses_bluetooth() => {
                self.end(WaitEnd::BluetoothOff, actions);
            }
            Phase::Owned(owner) => {
                owner.ending = Some(WaitEnd::BluetoothOff);
                self.stop_bluetooth_paths(actions);
                self.close_listen_server(actions);
            }
            Phase::Projecting { ending } => {
                *ending = Some(WaitEnd::BluetoothOff);
                self.stop_bluetooth_paths(actions);
                self.close_listen_server(actions);
            }
        }
    }

    fn stage_started(&mut self, path: WirelessPath, stage: WirelessStage) {
        if matches!(stage, WirelessStage::WifiJoin | WirelessStage::Projection) {
            self.start_refusals = 0;
        }
        match &mut self.phase {
            Phase::Owned(owner) if owner.path == path => owner.stage = Some(stage),
            Phase::Resting | Phase::Searching | Phase::Owned(_) | Phase::Projecting { .. } => {
                if let Run::Running { heard, .. } = self.paths.get(path) {
                    self.paths.set(
                        path,
                        Run::Running {
                            stage: Some(stage),
                            heard,
                        },
                    );
                }
            }
        }
    }

    fn bootstrap_heard(&mut self, path: WirelessPath) {
        if let Run::Running { stage, .. } = self.paths.get(path) {
            self.paths.set(path, Run::Running { stage, heard: true });
        }
    }

    fn answered(&mut self, path: WirelessPath, actions: &mut Vec<WaitAction>) {
        let Run::Running { stage, .. } = self.paths.get(path) else {
            return;
        };
        let allowed = self.phase == Phase::Searching
            || (self.phase == Phase::Resting && path == WirelessPath::Listen);
        if !allowed {
            self.stop(path, AfterStop::Idle, StopMode::Normal, actions);
            return;
        }
        self.paths.set(path, Run::Owns);
        self.phase = Phase::Owned(Owner {
            path,
            stage,
            granted: false,
            ending: None,
        });
        for other in WirelessPath::START_ORDER {
            if other != path {
                if other == WirelessPath::Listen && self.paths.listen_connecting_stage().is_none() {
                    continue;
                }
                let mode = if other == WirelessPath::RememberedWifi && path.uses_bluetooth() {
                    StopMode::HandoverWifi {
                        claimant: path,
                        vehicle: self.memory.vehicle().address.clone(),
                    }
                } else {
                    StopMode::Normal
                };
                self.stop(other, AfterStop::Idle, mode, actions);
            }
        }
        if path.uses_bluetooth() {
            self.remember(TripEvent::LinkCarried, actions);
        }
    }

    fn path_ended(
        &mut self,
        path: WirelessPath,
        result: PathResult,
        actions: &mut Vec<WaitAction>,
    ) {
        if let Phase::Owned(owner) = self.phase
            && owner.path == path
        {
            let restart = matches!(self.paths.get(path), Run::Stopping { restart: true });
            self.paths.set(path, Run::Idle);
            self.phase = Phase::Searching;
            self.owner_ended(owner, result, restart, actions);
            return;
        }
        match self.paths.get(path) {
            Run::Stopping { restart } => {
                let after = if restart {
                    Run::Wanted { held: None }
                } else {
                    Run::Idle
                };
                self.paths.set(path, after);
            }
            Run::Running { stage, .. } => {
                self.running_path_ended(path, stage, &result, actions);
            }
            Run::Idle | Run::Wanted { .. } | Run::Owns | Run::AwaitsSighting => {}
        }
    }

    fn clear_start_refusals_after_failure(
        &mut self,
        stage: Option<WirelessStage>,
        failure_reason: Option<FailureReason>,
    ) {
        if stage == Some(WirelessStage::VehicleWifiStart)
            && failure_reason.is_some_and(|reason| reason != FailureReason::VehicleWifiNotStarted)
        {
            self.start_refusals = 0;
        }
    }

    fn resting_path_ended(
        &mut self,
        path: WirelessPath,
        stage: Option<WirelessStage>,
        result: &PathResult,
        actions: &mut Vec<WaitAction>,
    ) {
        self.paths.set(path, Run::Idle);
        let reason = result.failure_reason();
        self.clear_start_refusals_after_failure(stage, reason);
        if path == WirelessPath::Listen {
            if reason.is_some_and(|reason| !Self::keep_listening_after(WaitEnd::Failed(reason))) {
                self.close_listen_server(actions);
            } else if self.phase == Phase::Resting
                && stage.is_some_and(|reached| reached != WirelessStage::Bluetooth)
            {
                self.want(WirelessPath::Listen);
            }
        }
    }

    fn record_search_failure(
        &mut self,
        path: WirelessPath,
        stage: Option<WirelessStage>,
        reason: FailureReason,
    ) {
        let attempt = FailedAttempt {
            path,
            reason,
            stage,
        };
        if self.connect_tapped {
            if attempt.priority() > 0
                && self
                    .search
                    .attempt_failure
                    .is_none_or(|earlier| attempt.priority() >= earlier.priority())
            {
                self.search.attempt_failure = Some(attempt);
            }
        } else if self.search.listening_failure.is_some() && attempt.priority() > 0 {
            self.search.listening_failure = Some(attempt);
        }
    }

    fn running_path_ended(
        &mut self,
        path: WirelessPath,
        stage: Option<WirelessStage>,
        result: &PathResult,
        actions: &mut Vec<WaitAction>,
    ) {
        if self.phase != Phase::Searching {
            self.resting_path_ended(path, stage, result, actions);
            return;
        }
        if path != WirelessPath::Listen
            || stage.is_some_and(|reached| reached != WirelessStage::Bluetooth)
        {
            self.record_attempt(path, stage, result);
        }
        let failure_reason = result.failure_reason();
        self.clear_start_refusals_after_failure(stage, failure_reason);
        if let Some(reason) = failure_reason
            && reason.needs_person()
        {
            if reason == FailureReason::VehicleNotPaired {
                self.memory = self.memory.requiring_bluetooth_bootstrap(false);
            }
            self.needs_person_reason = Some(reason);
            self.paths.set(path, Run::Idle);
            self.remember(TripEvent::NeedsPerson, actions);
            self.end(WaitEnd::NeedsPerson(reason), actions);
            return;
        }
        if let Some(reason) = failure_reason {
            self.record_search_failure(path, stage, reason);
        }
        let unanswered = path.left_unanswered(stage, result);
        if path == WirelessPath::RememberedWifi {
            if matches!(result, PathResult::ProjectionRefused) {
                self.search.remembered_wifi = RememberedWifiOutcome::Refused;
            } else if unanswered {
                self.search.remembered_wifi = RememberedWifiOutcome::Unanswered;
            }
        }
        let after = if unanswered {
            Run::AwaitsSighting
        } else {
            Run::Idle
        };
        self.paths.set(path, after);
        if path == WirelessPath::Listen && failure_reason.is_some() {
            if stage.is_some_and(|reached| reached != WirelessStage::Bluetooth) {
                if self.surroundings.link.vehicle_is_near() {
                    self.want(WirelessPath::Listen);
                }
            } else {
                self.search.listen_failed = true;
            }
        }
        if self.connect_tapped
            && !self.paths.has_active_dial()
            && self.paths.listen_connecting_stage().is_none()
        {
            let failure = match failure_reason {
                Some(reason) => self.search.attempt_failure.or(Some(FailedAttempt {
                    path,
                    reason,
                    stage,
                })),
                None => self.search.attempt_failure,
            };
            if let Some(failure) = failure {
                if self.surroundings.link.vehicle_is_near() {
                    self.keep_listening_after_failure(failure);
                } else {
                    self.end(WaitEnd::Failed(failure.reason), actions);
                }
            } else {
                self.connect_tapped = false;
            }
        }
        if let Some(reason) = failure_reason
            && self.phase == Phase::Searching
            && !self.paths.any_active()
        {
            self.end(WaitEnd::Failed(reason), actions);
        }
    }

    fn owner_ended(
        &mut self,
        owner: Owner,
        result: PathResult,
        restart: bool,
        actions: &mut Vec<WaitAction>,
    ) {
        self.record_attempt(owner.path, owner.stage, &result);
        match result {
            PathResult::Connected(network) => {
                let mut memory = RememberedVehicle::connected(
                    self.memory.vehicle().clone(),
                    network,
                    Some(&self.memory),
                );
                if owner.path == WirelessPath::RememberedWifi {
                    memory = memory.requiring_bluetooth_bootstrap(false);
                } else if owner.path.uses_bluetooth()
                    && self.search.remembered_wifi == RememberedWifiOutcome::Refused
                {
                    let refusals = memory.remembered_wifi_refusals().saturating_add(1);
                    memory = memory.with_remembered_wifi_refusals(refusals);
                    if refusals >= REFUSED_SEARCHES_FOR_BLUETOOTH_BOOTSTRAP {
                        memory = memory.requiring_bluetooth_bootstrap(true);
                    }
                }
                self.memory = memory;
                self.start_refusals = 0;
                self.needs_person_reason = None;
                self.search = Search::default();
                self.phase = Phase::Projecting {
                    ending: owner.ending,
                };
                actions.push(WaitAction::Connected(owner.path));
            }
            PathResult::Failed(reason) if reason.needs_person() => {
                if reason == FailureReason::VehicleNotPaired {
                    self.memory = self.memory.requiring_bluetooth_bootstrap(false);
                }
                let end = WaitEnd::NeedsPerson(reason);
                if owner.path == WirelessPath::Listen && Self::keep_listening_after(end) {
                    self.want(WirelessPath::Listen);
                }
                self.needs_person_reason = Some(reason);
                self.remember(TripEvent::NeedsPerson, actions);
                self.end(end, actions);
            }
            PathResult::Failed(_) | PathResult::ProjectionRefused | PathResult::Stopped => {
                if let Some(ending) = owner.ending {
                    if owner.path == WirelessPath::Listen && Self::keep_listening_after(ending) {
                        self.want(WirelessPath::Listen);
                    }
                    self.end(ending, actions);
                    return;
                }
                let failure_reason = result.failure_reason();
                self.clear_start_refusals_after_failure(owner.stage, failure_reason);
                if let Some(reason) = failure_reason
                    && !restart
                {
                    if self.connect_tapped && !self.surroundings.link.vehicle_is_near() {
                        let end = WaitEnd::Failed(reason);
                        if owner.path == WirelessPath::Listen && Self::keep_listening_after(end) {
                            self.want(WirelessPath::Listen);
                        }
                        self.end(end, actions);
                        return;
                    }
                    if (self.connect_tapped || self.search.listening_failure.is_some())
                        && self.surroundings.link.vehicle_is_near()
                    {
                        self.keep_listening_after_failure(FailedAttempt {
                            path: owner.path,
                            reason,
                            stage: owner.stage,
                        });
                    }
                }
                if owner.path == WirelessPath::RememberedWifi && failure_reason.is_some() {
                    self.search.remembered_wifi = if matches!(result, PathResult::ProjectionRefused)
                    {
                        RememberedWifiOutcome::Refused
                    } else {
                        RememberedWifiOutcome::Unanswered
                    };
                }
                self.want(WirelessPath::Listen);
                self.await_sighting(WirelessPath::Dial);
                if restart {
                    if self.connect_tapped {
                        self.want_idle_paths();
                    } else {
                        self.want(owner.path);
                    }
                }
            }
        }
    }

    fn projection_ended(&mut self, end: ProjectionEnd, actions: &mut Vec<WaitAction>) {
        let Phase::Projecting { ending } = self.phase else {
            return;
        };
        self.phase = Phase::Searching;
        self.connect_tapped = false;
        if let Some(ending) = ending {
            self.end(ending, actions);
            return;
        }
        if self.surroundings.link == Link::Down {
            self.end(WaitEnd::VehicleGone, actions);
            return;
        }
        if end == ProjectionEnd::ByPersonOnVehicle {
            self.remember(TripEvent::EndedOnVehicle, actions);
        }
        self.want(WirelessPath::Listen);
    }

    fn refused(&mut self, refusal: WaitRefusal, actions: &mut Vec<WaitAction>) {
        match self.phase {
            Phase::Resting => {
                if !Self::keep_listening_after(WaitEnd::Refused(refusal)) {
                    self.stop_every_path(actions);
                    self.close_listen_server(actions);
                }
            }
            Phase::Projecting { .. } => {}
            Phase::Searching | Phase::Owned(_) => {
                let end =
                    if self.connect_tapped && refusal == WaitRefusal::BackgroundStartNotAllowed {
                        WaitEnd::Failed(FailureReason::ConnectionFailed)
                    } else {
                        WaitEnd::Refused(refusal)
                    };
                self.end(end, actions);
            }
        }
    }

    fn stopped_by_user(&mut self, actions: &mut Vec<WaitAction>) {
        if self.phase == Phase::Resting {
            return;
        }
        self.connect_tapped = false;
        self.start_refusals = 0;
        if self.surroundings.link != Link::Down {
            self.remember(TripEvent::StoppedByUser, actions);
        }
        if matches!(self.phase, Phase::Projecting { .. }) {
            self.stop_dials(actions);
            return;
        }
        if self.surroundings.link == Link::Down {
            self.end(WaitEnd::StoppedByUser, actions);
            return;
        }
        self.stop_dials(actions);
        if matches!(self.paths.listen, Run::Owns) || self.paths.listen_connecting_stage().is_some()
        {
            self.stop(
                WirelessPath::Listen,
                AfterStop::Restart,
                StopMode::Normal,
                actions,
            );
        } else {
            self.want(WirelessPath::Listen);
        }
        self.phase = Phase::Searching;
        self.search = Search::default();
        actions.push(WaitAction::End(WaitEnd::StoppedByUser));
    }

    fn settle(&mut self, actions: &mut Vec<WaitAction>) {
        match &mut self.phase {
            Phase::Owned(owner) => {
                if !owner.granted && !self.paths.any_stopping() {
                    owner.granted = true;
                    actions.push(WaitAction::Grant(owner.path));
                }
                self.start_wanted_listen(actions);
            }
            Phase::Searching => self.start_wanted_paths(actions),
            Phase::Resting | Phase::Projecting { .. } => self.start_wanted_listen(actions),
        }
    }

    fn start_wanted_listen(&mut self, actions: &mut Vec<WaitAction>) {
        if matches!(self.paths.listen, Run::Wanted { .. }) {
            self.paths.set(
                WirelessPath::Listen,
                Run::Running {
                    stage: None,
                    heard: false,
                },
            );
            self.listen_server = ListenServer::Open;
            actions.push(WaitAction::Start(WirelessPath::Listen));
        }
    }

    fn start_wanted_paths(&mut self, actions: &mut Vec<WaitAction>) {
        for path in WirelessPath::START_ORDER {
            let Run::Wanted { held } = self.paths.get(path) else {
                continue;
            };
            match Hold::on(path, &self.hold_facts()) {
                None => {
                    self.paths.set(
                        path,
                        Run::Running {
                            stage: None,
                            heard: false,
                        },
                    );
                    if path == WirelessPath::Listen {
                        self.listen_server = ListenServer::Open;
                    }
                    if path == WirelessPath::Dial {
                        self.profile_disconnected_during_dial = false;
                        self.search.dialed = true;
                        if self
                            .search
                            .attempt_failure
                            .is_some_and(|failure| failure.path == WirelessPath::Dial)
                        {
                            self.search.attempt_failure = None;
                        }
                    }
                    actions.push(WaitAction::Start(path));
                }
                Some(hold) => {
                    if held != Some(hold) {
                        actions.push(WaitAction::Held { path, hold });
                    }
                    self.paths.set(path, Run::Wanted { held: Some(hold) });
                }
            }
        }
    }

    fn hold_facts(&self) -> HoldFacts<'_> {
        HoldFacts {
            memory: &self.memory,
            surroundings: self.surroundings,
            remembered_wifi_running: matches!(self.paths.remembered_wifi, Run::Running { .. }),
            first_dial_awaits_encryption: !self.search.dialed && self.encryption_followed,
            connect_tapped: self.connect_tapped,
        }
    }

    fn want_idle_paths(&mut self) {
        for path in WirelessPath::START_ORDER {
            if path != WirelessPath::RememberedWifi || self.remembered_wifi_usable() {
                self.want(path);
            }
        }
    }

    fn want(&mut self, path: WirelessPath) {
        match self.paths.get(path) {
            Run::Idle | Run::AwaitsSighting => self.paths.set(path, Run::Wanted { held: None }),
            Run::Stopping { .. } => self.paths.set(path, Run::Stopping { restart: true }),
            Run::Wanted { .. } | Run::Running { .. } | Run::Owns => {}
        }
    }

    fn await_sighting(&mut self, path: WirelessPath) {
        if self.paths.get(path) == Run::Idle {
            self.paths.set(path, Run::AwaitsSighting);
        }
    }

    fn remembered_wifi_usable(&self) -> bool {
        self.memory.network().is_some()
            && !self.memory.requires_bluetooth_bootstrap()
            && self.search.remembered_wifi == RememberedWifiOutcome::Untried
    }

    fn stop(
        &mut self,
        path: WirelessPath,
        after: AfterStop,
        mode: StopMode,
        actions: &mut Vec<WaitAction>,
    ) {
        let restart = matches!(after, AfterStop::Restart);
        match self.paths.get(path) {
            Run::Running { .. } | Run::Owns => {
                self.paths.set(path, Run::Stopping { restart });
                actions.push(WaitAction::Stop { path, mode });
            }
            Run::Stopping { .. } => self.paths.set(path, Run::Stopping { restart }),
            Run::Wanted { .. } | Run::AwaitsSighting => self.paths.set(path, Run::Idle),
            Run::Idle => {}
        }
    }

    fn stop_dials(&mut self, actions: &mut Vec<WaitAction>) {
        for path in [WirelessPath::RememberedWifi, WirelessPath::Dial] {
            self.stop(path, AfterStop::Idle, StopMode::Normal, actions);
        }
    }

    fn stop_every_path(&mut self, actions: &mut Vec<WaitAction>) {
        for path in WirelessPath::START_ORDER {
            self.stop(path, AfterStop::Idle, StopMode::Normal, actions);
        }
    }

    fn keep_listening_after_failure(&mut self, failure: FailedAttempt) {
        self.connect_tapped = false;
        self.search.attempt_failure = None;
        self.search.listening_failure = Some(failure);
        self.want(WirelessPath::Listen);
    }

    const fn keep_listening_after(end: WaitEnd) -> bool {
        match end {
            WaitEnd::BluetoothOff
            | WaitEnd::Refused(
                WaitRefusal::NearbyDevicesNotAllowed | WaitRefusal::AnotherConnectionActive,
            ) => false,
            WaitEnd::NeedsPerson(reason) | WaitEnd::Failed(reason) => !matches!(
                reason,
                FailureReason::BluetoothOff
                    | FailureReason::BluetoothUnavailable
                    | FailureReason::PermissionMissing
                    | FailureReason::VehicleNotPaired
            ),
            WaitEnd::VehicleGone
            | WaitEnd::StoppedByUser
            | WaitEnd::Refused(
                WaitRefusal::BackgroundStartNotAllowed | WaitRefusal::ServiceNotStarted,
            ) => true,
        }
    }

    fn close_listen_server(&mut self, actions: &mut Vec<WaitAction>) {
        if self.listen_server == ListenServer::Open {
            self.listen_server = ListenServer::Closed;
            actions.push(WaitAction::CloseListenServer);
        }
    }

    fn end(&mut self, end: WaitEnd, actions: &mut Vec<WaitAction>) {
        if Self::keep_listening_after(end) {
            self.stop_dials(actions);
            if matches!(self.paths.listen, Run::Owns)
                || self.paths.listen_connecting_stage().is_some()
            {
                self.stop(
                    WirelessPath::Listen,
                    AfterStop::Restart,
                    StopMode::Normal,
                    actions,
                );
            } else if self.bluetooth == BluetoothPower::On && !self.search.listen_failed {
                self.want(WirelessPath::Listen);
            }
        } else {
            self.stop_every_path(actions);
            self.close_listen_server(actions);
        }
        if !matches!(end, WaitEnd::Failed(FailureReason::VehicleWifiNotStarted)) {
            self.start_refusals = 0;
        }
        self.phase = Phase::Resting;
        self.search = Search::default();
        self.profile_disconnected_during_dial = false;
        self.connect_tapped = false;
        actions.push(WaitAction::End(end));
    }

    fn record_attempt(
        &mut self,
        path: WirelessPath,
        stage: Option<WirelessStage>,
        result: &PathResult,
    ) {
        let outcome = match result {
            PathResult::Connected(_) => AttemptOutcome::Connected,
            PathResult::Stopped => AttemptOutcome::Stopped,
            PathResult::ProjectionRefused => AttemptOutcome::ProjectionRefused,
            PathResult::Failed(reason) => AttemptOutcome::Failed(*reason),
        };
        self.attempt_sequence = self.attempt_sequence.wrapping_add(1);
        self.last_attempt = Some(AttemptSnapshot {
            path,
            stage,
            outcome,
            sequence: self.attempt_sequence,
        });
    }

    fn remember(&mut self, event: TripEvent, actions: &mut Vec<WaitAction>) {
        let after = self.memory.after(event);
        if after != self.memory {
            self.memory = after;
            actions.push(WaitAction::Remember(event));
        }
    }
}
