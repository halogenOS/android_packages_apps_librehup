// SPDX-License-Identifier: GPL-3.0-only
use std::marker::PhantomData;
use std::time::Duration;

use crate::Message;

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct ChannelId(u8);

impl ChannelId {
    pub const CONTROL: Self = Self(0);

    #[must_use]
    pub fn advertised(id: u32) -> Option<Self> {
        u8::try_from(id).ok().filter(|&id| id != 0).map(Self)
    }

    #[must_use]
    pub const fn number(self) -> u8 {
        self.0
    }

    pub(crate) const fn from_byte(number: u8) -> Self {
        Self(number)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Offer {
    pub channel: ChannelId,
    pub record: Vec<u8>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SessionTransition {
    DiscoveryCompleted,
    ShutdownRequested,
    SessionEnded,
}

pub struct Outbox<E> {
    channel: ChannelId,
    messages: Vec<Message>,
    events: Vec<E>,
    transition: Option<SessionTransition>,
    command_mismatch: bool,
    closed: bool,
}

impl<E> Outbox<E> {
    #[must_use]
    pub const fn new(channel: ChannelId) -> Self {
        Self {
            channel,
            messages: Vec::new(),
            events: Vec::new(),
            transition: None,
            command_mismatch: false,
            closed: false,
        }
    }

    #[must_use]
    pub const fn channel(&self) -> ChannelId {
        self.channel
    }

    pub fn send(&mut self, id: u16, body: Vec<u8>) {
        self.push(id, true, body);
    }

    pub fn send_plaintext(&mut self, id: u16, body: Vec<u8>) {
        self.push(id, false, body);
    }

    pub fn emit(&mut self, event: E) {
        self.events.push(event);
    }

    pub fn discovery_completed(&mut self) {
        self.transition = Some(SessionTransition::DiscoveryCompleted);
    }

    pub fn shutdown_requested(&mut self) {
        self.transition = Some(SessionTransition::ShutdownRequested);
    }

    pub fn session_ended(&mut self) {
        self.transition = Some(SessionTransition::SessionEnded);
    }

    pub fn close(&mut self) {
        self.closed = true;
    }

    #[must_use]
    pub const fn is_closed(&self) -> bool {
        self.closed
    }

    pub(crate) fn reject_command(&mut self) {
        self.command_mismatch = true;
    }

    #[must_use]
    pub fn into_parts(self) -> (Vec<Message>, Vec<E>) {
        (self.messages, self.events)
    }

    pub(crate) fn into_router_parts(self) -> RouterParts<E> {
        RouterParts {
            messages: self.messages,
            events: self.events,
            transition: self.transition,
            command_mismatch: self.command_mismatch,
            closed: self.closed,
        }
    }

    fn forward<F>(self, out: &mut Outbox<F>, map_event: impl FnMut(E) -> F) {
        out.messages.extend(self.messages);
        out.events.extend(self.events.into_iter().map(map_event));
        out.transition = self.transition;
        out.command_mismatch = self.command_mismatch;
        out.closed = self.closed;
    }

    fn push(&mut self, id: u16, encrypted: bool, body: Vec<u8>) {
        self.messages.push(Message::new(
            self.channel.number(),
            id,
            false,
            encrypted,
            body,
        ));
    }
}

pub(crate) struct RouterParts<E> {
    pub(crate) messages: Vec<Message>,
    pub(crate) events: Vec<E>,
    pub(crate) transition: Option<SessionTransition>,
    pub(crate) command_mismatch: bool,
    pub(crate) closed: bool,
}

pub trait Service: Send {
    type Command;
    type Event;
    type Error: std::error::Error + 'static;

    /// # Errors
    /// Returns an error when the service cannot start on an opened channel.
    fn opened(&mut self, now: Duration, out: &mut Outbox<Self::Event>) -> Result<(), Self::Error>;

    fn refused(&mut self, out: &mut Outbox<Self::Event>);

    /// # Errors
    /// Returns an error when the message breaks the session.
    fn receive(
        &mut self,
        message: &Message,
        now: Duration,
        out: &mut Outbox<Self::Event>,
    ) -> Result<(), Self::Error>;

    /// # Errors
    /// Returns an error when the command breaks the session.
    fn command(
        &mut self,
        command: Self::Command,
        now: Duration,
        out: &mut Outbox<Self::Event>,
    ) -> Result<(), Self::Error>;

    fn deadline(&self) -> Option<Duration> {
        None
    }

    /// # Errors
    /// Returns an error when an expired deadline breaks the session.
    fn advance(
        &mut self,
        _now: Duration,
        _out: &mut Outbox<Self::Event>,
    ) -> Result<(), Self::Error> {
        Ok(())
    }

    fn accepts_plaintext(&self, _id: u16) -> bool {
        false
    }
}

type SessionTypes<C, E, X> = PhantomData<fn() -> (C, E, X)>;

pub struct ServiceAdapter<S, C, E, X, MapCommand, MapEvent, MapError> {
    service: S,
    map_command: MapCommand,
    map_event: MapEvent,
    map_error: MapError,
    session_types: SessionTypes<C, E, X>,
}

impl<S, C, E, X, MapCommand, MapEvent, MapError>
    ServiceAdapter<S, C, E, X, MapCommand, MapEvent, MapError>
{
    #[must_use]
    pub const fn new(
        service: S,
        map_command: MapCommand,
        map_event: MapEvent,
        map_error: MapError,
    ) -> Self {
        Self {
            service,
            map_command,
            map_event,
            map_error,
            session_types: PhantomData,
        }
    }

    fn drive(
        &mut self,
        channel: ChannelId,
        out: &mut Outbox<E>,
        operation: impl FnOnce(&mut S, &mut Outbox<S::Event>) -> Result<(), S::Error>,
    ) -> Result<(), X>
    where
        S: Service,
        MapEvent: Fn(S::Event) -> E,
        MapError: Fn(S::Error) -> X,
    {
        let mut inner = Outbox::new(channel);
        let result = operation(&mut self.service, &mut inner);
        inner.forward(out, &self.map_event);
        result.map_err(&self.map_error)
    }
}

impl<S, C, E, X, MapCommand, MapEvent, MapError> Service
    for ServiceAdapter<S, C, E, X, MapCommand, MapEvent, MapError>
where
    S: Service,
    X: std::error::Error + 'static,
    MapCommand: Fn(C) -> Option<S::Command> + Send,
    MapEvent: Fn(S::Event) -> E + Send,
    MapError: Fn(S::Error) -> X + Send,
{
    type Command = C;
    type Event = E;
    type Error = X;

    fn opened(&mut self, now: Duration, out: &mut Outbox<E>) -> Result<(), X> {
        self.drive(out.channel(), out, |service, inner| {
            service.opened(now, inner)
        })
    }

    fn refused(&mut self, out: &mut Outbox<E>) {
        let mut inner = Outbox::new(out.channel());
        self.service.refused(&mut inner);
        inner.forward(out, &self.map_event);
    }

    fn receive(&mut self, message: &Message, now: Duration, out: &mut Outbox<E>) -> Result<(), X> {
        self.drive(out.channel(), out, |service, inner| {
            service.receive(message, now, inner)
        })
    }

    fn command(&mut self, command: C, now: Duration, out: &mut Outbox<E>) -> Result<(), X> {
        let Some(command) = (self.map_command)(command) else {
            out.reject_command();
            return Ok(());
        };
        self.drive(out.channel(), out, |service, inner| {
            service.command(command, now, inner)
        })
    }

    fn deadline(&self) -> Option<Duration> {
        self.service.deadline()
    }

    fn advance(&mut self, now: Duration, out: &mut Outbox<E>) -> Result<(), X> {
        self.drive(out.channel(), out, |service, inner| {
            service.advance(now, inner)
        })
    }

    fn accepts_plaintext(&self, id: u16) -> bool {
        self.service.accepts_plaintext(id)
    }
}
