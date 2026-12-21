// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

mod focus;
mod wire;

use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::num::TryFromIntError;
use std::time::Duration;

use librehup_aap_protocol::{ChannelId, Message, Offer, Outbox, Service};
use librehup_aap_registry::{ServiceCommand, ServiceEvent};

use focus::retry_delay;
pub use focus::{AudioFocus, NavigationFocus, SoundRole};

const DISCOVERY_REQUEST: u16 = 5;
const DISCOVERY_RESPONSE: u16 = 6;
const PING_REQUEST: u16 = 11;
const PING_RESPONSE: u16 = 12;
const NAVIGATION_FOCUS_REQUEST: u16 = 13;
const NAVIGATION_FOCUS_REPORT: u16 = 14;
const SHUTDOWN_REQUEST: u16 = 15;
const SHUTDOWN_RESPONSE: u16 = 16;
const AUDIO_FOCUS_REQUEST: u16 = 18;
const AUDIO_FOCUS_RESPONSE: u16 = 19;
const DISCOVERY_WAIT: Duration = Duration::from_secs(10);
const PING_INTERVAL: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Command {
    ReleaseAudioFocus,
    RequestAudioFocus,
    RequestNavigationFocus,
    Shutdown,
}

impl ServiceCommand for Command {
    const SERVICE: &'static str = "control service";
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Event {
    Discovered {
        offers: Vec<Offer>,
        vehicle: VehicleDescription,
    },
    AudioFocus(AudioFocus),
    AudioFocusReleased,
    NavigationFocus(NavigationFocus),
    SessionEnded(SessionEnd),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AudioFocusReleased;

impl ServiceEvent for AudioFocusReleased {}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VehicleDescription {
    pub driver_position: DriverPosition,
    pub receiver_status: ReceiverStatus,
}

impl ServiceEvent for VehicleDescription {}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DriverPosition {
    Left,
    Right,
    Center,
    Unknown,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ReceiverStatus {
    pub shows_clock: bool,
    pub shows_phone_signal: bool,
    pub shows_battery_level: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ShutdownReason {
    UserSelection,
    Unknown,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SessionEnd {
    LocalRequest,
    ShutdownResponse,
    VehicleRequest { reason: ShutdownReason },
}

impl ServiceEvent for SessionEnd {}

#[derive(Debug)]
pub enum Error {
    DiscoveryUnanswered,
    PlaintextDiscovery,
    UnexpectedDiscovery,
    MalformedDiscovery(prost::DecodeError),
    PingUnanswered,
    ShutdownUnanswered,
    TimestampOutOfRange(TryFromIntError),
}

impl Display for Error {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::DiscoveryUnanswered => formatter.write_str("discovery answer was not received"),
            Self::PlaintextDiscovery => formatter.write_str("discovery answer was not encrypted"),
            Self::UnexpectedDiscovery => {
                formatter.write_str("discovery answer arrived outside the discovery phase")
            }
            Self::MalformedDiscovery(_) => formatter.write_str("cannot decode discovery answer"),
            Self::PingUnanswered => formatter.write_str("previous ping is still unanswered"),
            Self::ShutdownUnanswered => {
                formatter.write_str("shutdown answer was not received after the final ping")
            }
            Self::TimestampOutOfRange(_) => {
                formatter.write_str("monotonic timestamp does not fit the ping message")
            }
        }
    }
}

impl StdError for Error {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::MalformedDiscovery(error) => Some(error),
            Self::TimestampOutOfRange(error) => Some(error),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Phase {
    Idle,
    AwaitingDiscovery,
    Running,
    Stopping,
    Ended,
    Failed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum PostShutdownPing {
    Pending,
    Sent,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ClockWait {
    Inactive,
    NeedsClock,
    Waiting(Duration),
}

impl ClockWait {
    const fn deadline(self) -> Option<Duration> {
        match self {
            Self::Inactive => None,
            Self::NeedsClock => Some(Duration::ZERO),
            Self::Waiting(deadline) => Some(deadline),
        }
    }
}

pub struct Control<R> {
    random: R,
    discovery_request: Vec<u8>,
    phase: Phase,
    discovery_wait: ClockWait,
    ping_wait: ClockWait,
    outstanding_ping: Option<i64>,
    post_shutdown_ping: PostShutdownPing,
    wants_audio_focus: bool,
    audio_focus_held: bool,
    awaiting_release: bool,
    gain_attempts: u32,
    next_gain_at: Option<Duration>,
}

impl<R> Control<R> {
    #[must_use]
    pub fn new(device_name: String, installation_id: String, random: R) -> Self {
        Self {
            random,
            discovery_request: wire::discovery_request(device_name, installation_id),
            phase: Phase::Idle,
            discovery_wait: ClockWait::Inactive,
            ping_wait: ClockWait::Inactive,
            outstanding_ping: None,
            post_shutdown_ping: PostShutdownPing::Pending,
            wants_audio_focus: false,
            audio_focus_held: false,
            awaiting_release: false,
            gain_attempts: 0,
            next_gain_at: None,
        }
    }

    fn fail(&mut self, error: Error) -> Result<(), Error> {
        self.phase = Phase::Failed;
        Err(error)
    }

    fn finish(&mut self, cause: SessionEnd, out: &mut Outbox<Event>) {
        self.phase = Phase::Ended;
        self.discovery_wait = ClockWait::Inactive;
        self.ping_wait = ClockWait::Inactive;
        self.next_gain_at = None;
        out.session_ended();
        out.emit(Event::SessionEnded(cause));
    }
}

impl<R: FnMut() -> u64> Control<R> {
    fn send_gain(&mut self, now: Duration, out: &mut Outbox<Event>) {
        out.send(AUDIO_FOCUS_REQUEST, wire::focus(1));
        self.gain_attempts = self.gain_attempts.saturating_add(1);
        let delay = retry_delay(self.gain_attempts, (self.random)());
        self.next_gain_at = Some(now.saturating_add(delay));
    }

    fn send_due_ping(&mut self, now: Duration, out: &mut Outbox<Event>) -> Result<(), Error> {
        if self.phase == Phase::Stopping {
            self.check_shutdown_answered()?;
        }
        let timestamp = i64::try_from(now.as_millis())
            .map_err(Error::TimestampOutOfRange)
            .inspect_err(|_| self.phase = Phase::Failed)?;
        out.send(PING_REQUEST, wire::ping_request(timestamp));
        self.outstanding_ping = Some(timestamp);
        self.ping_wait = ClockWait::Waiting(now.saturating_add(PING_INTERVAL));
        if self.phase == Phase::Stopping {
            self.post_shutdown_ping = PostShutdownPing::Sent;
        }
        Ok(())
    }

    fn check_shutdown_answered(&mut self) -> Result<(), Error> {
        if self.outstanding_ping.is_some() {
            return self.fail(Error::PingUnanswered);
        }
        if self.post_shutdown_ping == PostShutdownPing::Sent {
            return self.fail(Error::ShutdownUnanswered);
        }
        Ok(())
    }
}

impl<R: FnMut() -> u64 + Send> Service for Control<R> {
    type Command = Command;
    type Error = Error;
    type Event = Event;

    fn opened(&mut self, _now: Duration, out: &mut Outbox<Event>) -> Result<(), Error> {
        if self.phase == Phase::Idle {
            out.send(DISCOVERY_REQUEST, self.discovery_request.clone());
            self.discovery_wait = ClockWait::NeedsClock;
            self.phase = Phase::AwaitingDiscovery;
        }
        Ok(())
    }

    fn refused(&mut self, _out: &mut Outbox<Event>) {}

    fn receive(
        &mut self,
        message: &Message,
        now: Duration,
        out: &mut Outbox<Event>,
    ) -> Result<(), Error> {
        if matches!(self.phase, Phase::Ended | Phase::Failed) {
            return Ok(());
        }
        if message.id() == DISCOVERY_RESPONSE && self.phase == Phase::Stopping {
            return Ok(());
        }
        if message.id() == DISCOVERY_RESPONSE {
            return self.receive_discovery(message, now, out);
        }
        match message.id() {
            PING_REQUEST => {
                if message.is_encrypted() {
                    out.send(PING_RESPONSE, message.body().to_vec());
                } else {
                    out.send_plaintext(PING_RESPONSE, message.body().to_vec());
                }
            }
            PING_RESPONSE => {
                if wire::ping_timestamp(message.body()) == self.outstanding_ping {
                    self.outstanding_ping = None;
                }
            }
            AUDIO_FOCUS_RESPONSE if self.phase == Phase::Running && message.is_encrypted() => {
                self.receive_audio_focus(message.body(), now, out);
            }
            NAVIGATION_FOCUS_REPORT if self.phase == Phase::Running && message.is_encrypted() => {
                if let Some(mode) = wire::focus_mode(message.body()) {
                    let focus = NavigationFocus::from_wire(mode);
                    out.emit(Event::NavigationFocus(focus));
                }
            }
            SHUTDOWN_REQUEST => {
                let reason = match wire::shutdown_reason(message.body()) {
                    Some(1) => ShutdownReason::UserSelection,
                    _ => ShutdownReason::Unknown,
                };
                if message.is_encrypted() {
                    out.send(SHUTDOWN_RESPONSE, wire::success_status());
                } else {
                    out.send_plaintext(SHUTDOWN_RESPONSE, wire::success_status());
                }
                self.finish(SessionEnd::VehicleRequest { reason }, out);
            }
            SHUTDOWN_RESPONSE if self.phase == Phase::Stopping => {
                self.finish(SessionEnd::ShutdownResponse, out);
            }
            _ => {}
        }
        Ok(())
    }

    fn command(
        &mut self,
        command: Command,
        now: Duration,
        out: &mut Outbox<Event>,
    ) -> Result<(), Error> {
        match command {
            Command::ReleaseAudioFocus if self.phase == Phase::Running => {
                self.wants_audio_focus = false;
                self.audio_focus_held = false;
                self.awaiting_release = true;
                self.next_gain_at = None;
                out.send(AUDIO_FOCUS_REQUEST, wire::focus(4));
                out.emit(Event::AudioFocusReleased);
            }
            Command::RequestAudioFocus if self.phase == Phase::Running => {
                let new_request = !self.wants_audio_focus;
                self.wants_audio_focus = true;
                if self.audio_focus_held {
                    self.next_gain_at = None;
                } else if new_request || self.next_gain_at.is_none() {
                    self.gain_attempts = 0;
                    self.send_gain(now, out);
                }
            }
            Command::RequestNavigationFocus if self.phase == Phase::Running => {
                out.send(
                    NAVIGATION_FOCUS_REQUEST,
                    wire::focus(NavigationFocus::Projected.wire_value()),
                );
            }
            Command::Shutdown if self.phase == Phase::Idle => {
                self.finish(SessionEnd::LocalRequest, out);
            }
            Command::Shutdown
                if matches!(self.phase, Phase::AwaitingDiscovery | Phase::Running) =>
            {
                out.send(SHUTDOWN_REQUEST, wire::shutdown_request(1));
                self.phase = Phase::Stopping;
                self.discovery_wait = ClockWait::Inactive;
                self.wants_audio_focus = false;
                self.next_gain_at = None;
                self.outstanding_ping = None;
                self.post_shutdown_ping = PostShutdownPing::Pending;
                if self.ping_wait == ClockWait::Inactive {
                    self.ping_wait = ClockWait::NeedsClock;
                }
                out.shutdown_requested();
            }
            _ => {}
        }
        Ok(())
    }

    fn deadline(&self) -> Option<Duration> {
        let mut deadline = match self.phase {
            Phase::AwaitingDiscovery => self.discovery_wait.deadline(),
            Phase::Running | Phase::Stopping => self.ping_wait.deadline(),
            Phase::Idle | Phase::Ended | Phase::Failed => None,
        };
        if self.phase == Phase::Running
            && let Some(candidate) = self.next_gain_at
        {
            deadline = Some(deadline.map_or(candidate, |current| current.min(candidate)));
        }
        deadline
    }

    fn advance(&mut self, now: Duration, out: &mut Outbox<Event>) -> Result<(), Error> {
        if self.phase == Phase::AwaitingDiscovery {
            match self.discovery_wait {
                ClockWait::NeedsClock => {
                    self.discovery_wait = ClockWait::Waiting(now.saturating_add(DISCOVERY_WAIT));
                }
                ClockWait::Waiting(deadline) if now >= deadline => {
                    return self.fail(Error::DiscoveryUnanswered);
                }
                ClockWait::Inactive | ClockWait::Waiting(_) => {}
            }
        }
        if matches!(self.phase, Phase::Running | Phase::Stopping) {
            match self.ping_wait {
                ClockWait::NeedsClock => {
                    self.ping_wait = ClockWait::Waiting(now.saturating_add(PING_INTERVAL));
                }
                ClockWait::Waiting(deadline) if now >= deadline => {
                    self.send_due_ping(now, out)?;
                }
                ClockWait::Inactive | ClockWait::Waiting(_) => {}
            }
        }
        if self.phase == Phase::Running
            && self.wants_audio_focus
            && !self.audio_focus_held
            && self.next_gain_at.is_some_and(|deadline| now >= deadline)
        {
            self.send_gain(now, out);
        }
        Ok(())
    }

    fn accepts_plaintext(&self, _id: u16) -> bool {
        true
    }
}

impl<R> Control<R> {
    fn receive_discovery(
        &mut self,
        message: &Message,
        _now: Duration,
        out: &mut Outbox<Event>,
    ) -> Result<(), Error> {
        if !message.is_encrypted() {
            return self.fail(Error::PlaintextDiscovery);
        }
        if self.phase != Phase::AwaitingDiscovery {
            return self.fail(Error::UnexpectedDiscovery);
        }
        let discovery = match wire::decode_discovery(message.body()) {
            Ok(discovery) => discovery,
            Err(error) => return self.fail(Error::MalformedDiscovery(error)),
        };
        let offers = discovery
            .channels
            .into_iter()
            .filter_map(|record| {
                let channel = ChannelId::advertised(wire::channel_id(&record)?)?;
                Some(Offer { channel, record })
            })
            .collect();
        let configuration = discovery.session_configuration.unwrap_or(0);
        let vehicle = VehicleDescription {
            driver_position: match discovery.driver_position {
                Some(0) => DriverPosition::Left,
                Some(1) => DriverPosition::Right,
                Some(2) => DriverPosition::Center,
                _ => DriverPosition::Unknown,
            },
            receiver_status: ReceiverStatus {
                shows_clock: discovery.hide_clock.unwrap_or(false) || (configuration & 1 != 0),
                shows_phone_signal: configuration & 2 != 0,
                shows_battery_level: configuration & 4 != 0,
            },
        };
        self.phase = Phase::Running;
        self.discovery_wait = ClockWait::Inactive;
        self.ping_wait = ClockWait::NeedsClock;
        out.discovery_completed();
        out.emit(Event::Discovered { offers, vehicle });
        Ok(())
    }

    fn receive_audio_focus(&mut self, body: &[u8], now: Duration, out: &mut Outbox<Event>) {
        let Some(focus) = wire::focus_mode(body).and_then(AudioFocus::from_wire) else {
            return;
        };
        let plays_sound = focus.allows(SoundRole::Media);
        self.audio_focus_held = plays_sound;
        if std::mem::take(&mut self.awaiting_release) && !plays_sound {
            return;
        }
        if plays_sound {
            self.next_gain_at = None;
        } else if self.wants_audio_focus && self.next_gain_at.is_none() {
            self.gain_attempts = 0;
            self.next_gain_at = Some(now);
        }
        out.emit(Event::AudioFocus(focus));
    }
}
