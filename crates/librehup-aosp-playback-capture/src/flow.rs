// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeSet;
use std::fmt::{Display, Formatter};

use librehup_aosp_permissions::Abilities;
use librehup_hosted_audio::{StreamId, VehicleAudioChannel, VehicleFormat};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AudioPath {
    Routed,
    DirectOutputs,
    NeedsCapture,
}

impl AudioPath {
    /// # Errors
    /// Returns the failure of the probe.
    pub fn choose<E>(
        abilities: Abilities,
        probe_direct_outputs: impl FnOnce() -> Result<DirectOutputsApi, E>,
    ) -> Result<Self, E> {
        if !abilities.audio_routing {
            return Ok(Self::NeedsCapture);
        }
        probe_direct_outputs().map(|direct_outputs| match direct_outputs {
            DirectOutputsApi::Offered => Self::DirectOutputs,
            DirectOutputsApi::Missing => Self::Routed,
        })
    }

    const fn privileged(self) -> Option<PrivilegedPath> {
        match self {
            Self::Routed => Some(PrivilegedPath::Routed),
            Self::DirectOutputs => Some(PrivilegedPath::DirectOutputs),
            Self::NeedsCapture => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum PrivilegedPath {
    Routed,
    DirectOutputs,
}

impl PrivilegedPath {
    const fn start(self, channel: VehicleAudioChannel, vehicle: VehicleFormat) -> CaptureAction {
        match self {
            Self::Routed => CaptureAction::Reroute(channel),
            Self::DirectOutputs => CaptureAction::UseDirectOutputs { channel, vehicle },
        }
    }

    const fn stop(self, channel: VehicleAudioChannel) -> CaptureAction {
        match self {
            Self::Routed => CaptureAction::StopReroute(channel),
            Self::DirectOutputs => CaptureAction::StopDirectOutputs(channel),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DirectOutputsApi {
    Offered,
    Missing,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConsentRefusal {
    MicrophoneDenied,
    MicrophoneNoLongerAsked,
    ProjectionDeclined,
    ScreenClosed,
}

impl Display for ConsentRefusal {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::MicrophoneDenied => "the user did not allow librehup to record audio",
            Self::MicrophoneNoLongerAsked => {
                "the user did not allow librehup to record audio. The system no longer asks."
            }
            Self::ProjectionDeclined => "the user declined the capture",
            Self::ScreenClosed => "the consent screen closed without an answer",
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConsentAnswer {
    Given,
    Refused(ConsentRefusal),
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct AskId(u64);

#[derive(Debug, Eq, PartialEq)]
pub enum CaptureAction {
    ShowOffer,
    RemoveOffer,
    CloseAskedScreen,
    StartCapture,
    StopCapture(StreamId),
    UseDirectOutputs {
        channel: VehicleAudioChannel,
        vehicle: VehicleFormat,
    },
    StopDirectOutputs(VehicleAudioChannel),
    Reroute(VehicleAudioChannel),
    StopReroute(VehicleAudioChannel),
}

#[derive(Debug, Eq, PartialEq)]
pub enum OpenedScreen {
    Ask(AskId),
    Close(Vec<CaptureAction>),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AnsweredScreen {
    Close,
    OpenAppSettings,
}

#[derive(Debug, Eq, PartialEq)]
pub struct ConsentFollowUp {
    pub screen: AnsweredScreen,
    pub actions: Vec<CaptureAction>,
}

enum State<S> {
    Idle,
    Offered(S),
    Asking {
        session: S,
        ask: AskId,
    },
    Running {
        session: S,
        stream: StreamId,
    },
    Privileged {
        session: S,
        path: PrivilegedPath,
        channels: BTreeSet<VehicleAudioChannel>,
    },
}

pub struct CaptureFlow<S> {
    state: State<S>,
    next_ask: AskId,
}

impl<S> Default for CaptureFlow<S> {
    fn default() -> Self {
        Self {
            state: State::Idle,
            next_ask: AskId(0),
        }
    }
}

impl<S: Copy + Eq> CaptureFlow<S> {
    #[must_use]
    pub fn launched(&self) -> Vec<CaptureAction> {
        match self.state {
            State::Idle => vec![CaptureAction::RemoveOffer],
            State::Offered(_)
            | State::Asking { .. }
            | State::Running { .. }
            | State::Privileged { .. } => Vec::new(),
        }
    }

    pub fn vehicle_channel_ready(
        &mut self,
        session: S,
        channel: VehicleAudioChannel,
        vehicle: VehicleFormat,
        path: AudioPath,
    ) -> Vec<CaptureAction> {
        let mut actions = match self.session() {
            Some(current) if current != session => self.vehicle_ended(current),
            _ => Vec::new(),
        };
        match (path.privileged(), &mut self.state) {
            (None, State::Idle) if channel == VehicleAudioChannel::Media => {
                self.state = State::Offered(session);
                actions.push(CaptureAction::ShowOffer);
            }
            (Some(path), State::Idle) => {
                self.state = State::Privileged {
                    session,
                    path,
                    channels: BTreeSet::from([channel]),
                };
                actions.push(path.start(channel, vehicle));
            }
            (
                Some(path),
                State::Privileged {
                    path: current,
                    channels,
                    ..
                },
            ) if *current == path => {
                let new_channel = channels.insert(channel);
                match path {
                    PrivilegedPath::DirectOutputs => actions.push(path.start(channel, vehicle)),
                    PrivilegedPath::Routed if new_channel => {
                        actions.push(path.start(channel, vehicle));
                    }
                    PrivilegedPath::Routed => {}
                }
            }
            _ => {}
        }
        actions
    }

    pub fn vehicle_channel_ended(
        &mut self,
        session: S,
        channel: VehicleAudioChannel,
    ) -> Vec<CaptureAction> {
        if self.session() != Some(session) {
            return Vec::new();
        }
        match &mut self.state {
            State::Privileged { path, channels, .. } => {
                let path = *path;
                if !channels.remove(&channel) {
                    return Vec::new();
                }
                if channels.is_empty() {
                    self.state = State::Idle;
                }
                vec![path.stop(channel)]
            }
            State::Idle | State::Offered(_) | State::Asking { .. } | State::Running { .. }
                if channel == VehicleAudioChannel::Media =>
            {
                self.end_session()
            }
            State::Idle | State::Offered(_) | State::Asking { .. } | State::Running { .. } => {
                Vec::new()
            }
        }
    }

    pub fn vehicle_ended(&mut self, session: S) -> Vec<CaptureAction> {
        if self.session() != Some(session) {
            return Vec::new();
        }
        self.end_session()
    }

    pub fn diversion_ended(&mut self, channel: VehicleAudioChannel) {
        if let State::Privileged { channels, .. } = &mut self.state
            && channels.remove(&channel)
            && channels.is_empty()
        {
            self.state = State::Idle;
        }
    }

    fn end_session(&mut self) -> Vec<CaptureAction> {
        match std::mem::replace(&mut self.state, State::Idle) {
            State::Idle | State::Offered(_) => vec![CaptureAction::RemoveOffer],
            State::Asking { .. } => {
                vec![CaptureAction::RemoveOffer, CaptureAction::CloseAskedScreen]
            }
            State::Running { stream, .. } => vec![CaptureAction::StopCapture(stream)],
            State::Privileged { path, channels, .. } => channels
                .into_iter()
                .map(|channel| path.stop(channel))
                .collect(),
        }
    }

    pub fn consent_opened(&mut self) -> OpenedScreen {
        match self.state {
            State::Offered(session) => {
                let ask = self.next_ask;
                self.next_ask = AskId(ask.0.wrapping_add(1));
                self.state = State::Asking { session, ask };
                OpenedScreen::Ask(ask)
            }
            State::Idle | State::Privileged { .. } => {
                OpenedScreen::Close(vec![CaptureAction::RemoveOffer])
            }
            State::Asking { .. } | State::Running { .. } => OpenedScreen::Close(Vec::new()),
        }
    }

    pub fn consent_answered(&mut self, ask: AskId, answer: ConsentAnswer) -> ConsentFollowUp {
        let Some(session) = self.asking_in(ask) else {
            return ConsentFollowUp {
                screen: AnsweredScreen::Close,
                actions: Vec::new(),
            };
        };
        self.state = State::Offered(session);
        match answer {
            ConsentAnswer::Given => ConsentFollowUp {
                screen: AnsweredScreen::Close,
                actions: vec![CaptureAction::StartCapture],
            },
            ConsentAnswer::Refused(ConsentRefusal::MicrophoneNoLongerAsked) => ConsentFollowUp {
                screen: AnsweredScreen::OpenAppSettings,
                actions: vec![CaptureAction::ShowOffer],
            },
            ConsentAnswer::Refused(
                ConsentRefusal::MicrophoneDenied
                | ConsentRefusal::ProjectionDeclined
                | ConsentRefusal::ScreenClosed,
            ) => ConsentFollowUp {
                screen: AnsweredScreen::Close,
                actions: vec![CaptureAction::ShowOffer],
            },
        }
    }

    pub fn consent_failed(&mut self, ask: AskId) {
        if let Some(session) = self.asking_in(ask) {
            self.state = State::Offered(session);
        }
    }

    pub fn capture_started(&mut self, stream: StreamId) -> Vec<CaptureAction> {
        let State::Offered(session) = self.state else {
            return vec![CaptureAction::StopCapture(stream)];
        };
        self.state = State::Running { session, stream };
        vec![CaptureAction::RemoveOffer]
    }

    pub fn capture_start_failed(&mut self, opened: Option<StreamId>) -> Vec<CaptureAction> {
        let offer = matches!(self.state, State::Offered(_)).then_some(CaptureAction::ShowOffer);
        opened
            .map(CaptureAction::StopCapture)
            .into_iter()
            .chain(offer)
            .collect()
    }

    pub fn capture_ended(&mut self, ended: StreamId) -> Vec<CaptureAction> {
        let State::Running { session, stream } = self.state else {
            return Vec::new();
        };
        if stream != ended {
            return Vec::new();
        }
        self.state = State::Offered(session);
        vec![CaptureAction::StopCapture(stream), CaptureAction::ShowOffer]
    }

    const fn session(&self) -> Option<S> {
        match &self.state {
            State::Idle => None,
            State::Offered(session)
            | State::Asking { session, .. }
            | State::Running { session, .. }
            | State::Privileged { session, .. } => Some(*session),
        }
    }

    fn asking_in(&self, answered: AskId) -> Option<S> {
        match self.state {
            State::Asking { session, ask } if ask == answered => Some(session),
            State::Idle
            | State::Offered(_)
            | State::Asking { .. }
            | State::Running { .. }
            | State::Privileged { .. } => None,
        }
    }
}
