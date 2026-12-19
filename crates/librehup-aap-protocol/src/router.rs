// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use prost::Message as _;

use crate::link::Incoming;
use crate::service::SessionTransition;
use crate::{ChannelId, Link, Message, Outbox, RouterError, Service};

const OPEN_REQUEST: u16 = 7;
const OPEN_RESPONSE: u16 = 8;

#[derive(prost::Message)]
struct OpenRequest {
    #[prost(int32, required, tag = "1")]
    priority: i32,
    #[prost(uint32, required, tag = "2")]
    channel: u32,
}

#[derive(prost::Message)]
struct Status {
    #[prost(int32, optional, tag = "1")]
    status: Option<i32>,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum ChannelState {
    Opening,
    Open,
    Closed,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum SessionPhase {
    Discovery,
    Running,
    Stopping,
    Ended,
}

struct Registered<C, E, X> {
    channel: ChannelId,
    service: Box<dyn Service<Command = C, Event = E, Error = X>>,
    state: ChannelState,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReceiveStatus {
    MessageDispatched,
    WaitingForInput,
    SessionEnded,
}

pub struct Router<C, E, X> {
    link: Link,
    services: Vec<Registered<C, E, X>>,
    channels: [Option<usize>; 256],
    phase: SessionPhase,
    events: Vec<E>,
    command_mismatch: bool,
    failed: bool,
}

impl<C: 'static, E: 'static, X: std::error::Error + 'static> Router<C, E, X> {
    /// # Errors
    /// Returns an error when the control service cannot open or the router cannot send the
    /// initial output.
    pub fn new(
        link: Link,
        control: impl Service<Command = C, Event = E, Error = X> + 'static,
        now: Duration,
    ) -> Result<Self, RouterError<X>> {
        let mut channels = [None; 256];
        channels[0] = Some(0);
        let mut router = Self {
            link,
            services: vec![Registered {
                channel: ChannelId::CONTROL,
                service: Box::new(control),
                state: ChannelState::Open,
            }],
            channels,
            phase: SessionPhase::Discovery,
            events: Vec::new(),
            command_mismatch: false,
            failed: false,
        };
        router.run_terminal(|router| router.open_service(0, now))?;
        Ok(router)
    }

    /// # Errors
    /// Rejects a duplicate channel. A failed open request makes the router terminal.
    pub fn register(
        &mut self,
        channel: ChannelId,
        service: impl Service<Command = C, Event = E, Error = X> + 'static,
    ) -> Result<(), RouterError<X>> {
        self.ensure_active()?;
        if self.find(channel).is_some() {
            return Err(RouterError::ChannelAlreadyClaimed(channel));
        }
        let index = self.services.len();
        self.services.push(Registered {
            channel,
            service: Box::new(service),
            state: ChannelState::Opening,
        });
        self.channels[usize::from(channel.number())] = Some(index);
        self.run_terminal(|router| {
            let request = OpenRequest {
                priority: 0,
                channel: u32::from(channel.number()),
            };
            router.link.send(&Message::new(
                channel.number(),
                OPEN_REQUEST,
                true,
                true,
                request.encode_to_vec(),
            ))?;
            Ok(())
        })
    }

    /// # Errors
    /// Link and service failures, and rejected plaintext messages, make the router terminal.
    pub fn receive(&mut self, bytes: &[u8], now: Duration) -> Result<(), RouterError<X>> {
        let mut input = bytes;
        loop {
            match self.receive_next(input, now)? {
                ReceiveStatus::MessageDispatched => input = &[],
                ReceiveStatus::WaitingForInput | ReceiveStatus::SessionEnded => return Ok(()),
            }
        }
    }

    /// # Errors
    /// Link and service failures, and rejected plaintext messages, make the router terminal.
    pub fn receive_next(
        &mut self,
        bytes: &[u8],
        now: Duration,
    ) -> Result<ReceiveStatus, RouterError<X>> {
        self.run_terminal(|router| {
            if router.phase == SessionPhase::Ended {
                return Ok(ReceiveStatus::SessionEnded);
            }
            router.link.push(bytes)?;
            loop {
                let phase = router.phase;
                let mut rejection = None;
                let next =
                    router
                        .link
                        .receive_next(&mut |channel, id| match Self::admit_plaintext(
                            phase, channel, id,
                        ) {
                            Ok(()) => true,
                            Err(error) => {
                                rejection = Some(error);
                                false
                            }
                        })?;
                if let Some(error) = rejection {
                    return Err(error);
                }
                match next {
                    Incoming::Message(message) => {
                        router.receive_message(&message, now)?;
                        return Ok(ReceiveStatus::MessageDispatched);
                    }
                    Incoming::Incomplete => {}
                    Incoming::Empty => return Ok(ReceiveStatus::WaitingForInput),
                }
            }
        })
    }

    /// # Errors
    /// Rejects unknown, unopened, closed and mismatched commands, and service and link failures
    /// make the router terminal.
    pub fn command(
        &mut self,
        channel: ChannelId,
        command: C,
        now: Duration,
    ) -> Result<(), RouterError<X>> {
        self.ensure_active()?;
        let index = self
            .find(channel)
            .ok_or(RouterError::UnknownChannel(channel))?;
        if self.services[index].state == ChannelState::Closed {
            return Err(RouterError::ChannelClosed(channel));
        }
        if self.phase == SessionPhase::Ended || (self.phase == SessionPhase::Stopping && index != 0)
        {
            return Ok(());
        }
        if self.services[index].state != ChannelState::Open {
            return Err(RouterError::ChannelNotOpen(channel));
        }
        self.run_terminal(|router| {
            router.drive(index, |service, out| service.command(command, now, out))
        })?;
        if std::mem::take(&mut self.command_mismatch) {
            return Err(RouterError::CommandMismatch(channel));
        }
        Ok(())
    }

    #[must_use]
    pub fn next_deadline(&self) -> Option<Duration> {
        if self.failed || self.phase == SessionPhase::Ended {
            return None;
        }
        self.services
            .iter()
            .enumerate()
            .filter(|&(index, _)| self.advances(index))
            .filter_map(|(_, entry)| entry.service.deadline())
            .min()
    }

    /// # Errors
    /// A service or link failure makes the router terminal.
    pub fn advance(&mut self, now: Duration) -> Result<(), RouterError<X>> {
        self.run_terminal(|router| {
            for index in 0..router.services.len() {
                if router.phase == SessionPhase::Ended {
                    break;
                }
                if router.advances(index)
                    && router.services[index]
                        .service
                        .deadline()
                        .is_some_and(|deadline| deadline <= now)
                {
                    router.drive(index, |service, out| service.advance(now, out))?;
                }
            }
            Ok(())
        })
    }

    #[must_use]
    pub fn take_output(&mut self) -> Vec<u8> {
        self.link.take_output()
    }

    #[must_use]
    pub fn take_events(&mut self) -> Vec<E> {
        std::mem::take(&mut self.events)
    }

    fn admit_plaintext(phase: SessionPhase, channel: u8, id: u16) -> Result<(), RouterError<X>> {
        let channel = ChannelId::from_byte(channel);
        match phase {
            SessionPhase::Discovery => Err(RouterError::ServiceBeforeDiscovery(channel)),
            SessionPhase::Running => Err(RouterError::PlaintextMessageRejected { channel, id }),
            SessionPhase::Stopping | SessionPhase::Ended => Ok(()),
        }
    }

    fn receive_message(&mut self, message: &Message, now: Duration) -> Result<(), RouterError<X>> {
        if message.channel() == 0 {
            self.check_encryption(0, message)?;
            return self.drive(0, |service, out| service.receive(message, now, out));
        }
        match self.phase {
            SessionPhase::Discovery => {
                return Err(RouterError::ServiceBeforeDiscovery(ChannelId::from_byte(
                    message.channel(),
                )));
            }
            SessionPhase::Stopping | SessionPhase::Ended => return Ok(()),
            SessionPhase::Running => {}
        }
        let Some(index) = self.find(ChannelId::from_byte(message.channel())) else {
            return Ok(());
        };
        if self.services[index].state == ChannelState::Opening
            && message.is_control()
            && message.id() == OPEN_RESPONSE
        {
            return self.answer_open(index, message, now);
        }
        if self.services[index].state == ChannelState::Closed || message.is_control() {
            return Ok(());
        }
        self.drive(index, |service, out| service.receive(message, now, out))
    }

    fn answer_open(
        &mut self,
        index: usize,
        message: &Message,
        now: Duration,
    ) -> Result<(), RouterError<X>> {
        let opened = Status::decode(message.body())
            .ok()
            .and_then(|status| status.status)
            == Some(0);
        if opened {
            self.services[index].state = ChannelState::Open;
            return self.open_service(index, now);
        }
        self.services[index].state = ChannelState::Closed;
        let mut out = Outbox::new(self.services[index].channel);
        self.services[index].service.refused(&mut out);
        self.flush(index, out)
    }

    fn check_encryption(&self, index: usize, message: &Message) -> Result<(), RouterError<X>> {
        if message.is_encrypted() || self.services[index].service.accepts_plaintext(message.id()) {
            return Ok(());
        }
        Err(RouterError::PlaintextMessageRejected {
            channel: self.services[index].channel,
            id: message.id(),
        })
    }

    fn open_service(&mut self, index: usize, now: Duration) -> Result<(), RouterError<X>> {
        self.drive(index, |service, out| service.opened(now, out))
    }

    fn drive(
        &mut self,
        index: usize,
        operation: impl FnOnce(
            &mut dyn Service<Command = C, Event = E, Error = X>,
            &mut Outbox<E>,
        ) -> Result<(), X>,
    ) -> Result<(), RouterError<X>> {
        let channel = self.services[index].channel;
        let mut out = Outbox::new(channel);
        let result = operation(&mut *self.services[index].service, &mut out);
        self.flush(index, out)?;
        result.map_err(|error| RouterError::Service { channel, error })
    }

    fn flush(&mut self, index: usize, out: Outbox<E>) -> Result<(), RouterError<X>> {
        let parts = out.into_router_parts();
        self.events.extend(parts.events);
        for message in parts.messages {
            self.link.send(&message)?;
        }
        if parts.closed {
            self.services[index].state = ChannelState::Closed;
        }
        if let Some(transition) = parts.transition {
            self.phase = match transition {
                SessionTransition::DiscoveryCompleted => SessionPhase::Running,
                SessionTransition::ShutdownRequested => SessionPhase::Stopping,
                SessionTransition::SessionEnded => SessionPhase::Ended,
            };
        }
        self.command_mismatch |= parts.command_mismatch;
        Ok(())
    }

    fn advances(&self, index: usize) -> bool {
        self.services[index].state != ChannelState::Closed
            && (self.phase != SessionPhase::Stopping || index == 0)
    }

    fn find(&self, channel: ChannelId) -> Option<usize> {
        self.channels[usize::from(channel.number())]
    }

    fn ensure_active(&self) -> Result<(), RouterError<X>> {
        if self.failed {
            Err(RouterError::RouterFailed)
        } else {
            Ok(())
        }
    }

    fn run_terminal<T>(
        &mut self,
        operation: impl FnOnce(&mut Self) -> Result<T, RouterError<X>>,
    ) -> Result<T, RouterError<X>> {
        self.ensure_active()?;
        match operation(self) {
            Ok(value) => Ok(value),
            Err(error) => {
                self.failed = true;
                Err(error)
            }
        }
    }
}
