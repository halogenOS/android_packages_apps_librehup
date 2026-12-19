// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use librehup_aap_protocol::{ChannelId, Message, Outbox, Router, Service, ServiceAdapter};
use rustls::ClientConnection;

use super::super::support::{
    TestResult, TestServiceError, authenticated_link, decode_wire, decrypt_records,
    encrypted_control_message,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Operation {
    Open,
    Receive,
    Command,
    Advance,
}

#[derive(Debug, Eq, PartialEq)]
pub(super) enum ServiceEvent {
    Opened(u8),
    Refused(u8),
    Received(u8, u16, Vec<u8>),
    Command(u8, u8),
    Advanced(u8),
}

#[derive(Debug, Eq, PartialEq)]
pub(super) struct SessionEvent(pub(super) ServiceEvent);

#[derive(Debug, Eq, PartialEq)]
pub(super) enum SessionCommand {
    Service(u8),
    Commandless,
}

pub(super) struct ServiceCommand(u8);

#[derive(Clone, Copy, Eq, PartialEq)]
enum DiscoveryTransition {
    OnOpen,
    OnReceive,
    Never,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum CommandTransition {
    Unchanged,
    Shutdown,
    Close,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum ReceiveTransition {
    Unchanged,
    Ended,
}

pub(super) struct TestService {
    channel: u8,
    deadline: Option<Duration>,
    plaintext_ids: Vec<u16>,
    fail_on: Option<Operation>,
    output_on_open: bool,
    output_on_receive: bool,
    discovery: DiscoveryTransition,
    command_transition: CommandTransition,
    receive_transition: ReceiveTransition,
}

impl TestService {
    pub(super) fn new(channel: u8) -> Self {
        Self {
            channel,
            deadline: None,
            plaintext_ids: Vec::new(),
            fail_on: None,
            output_on_open: false,
            output_on_receive: false,
            discovery: DiscoveryTransition::OnOpen,
            command_transition: CommandTransition::Unchanged,
            receive_transition: ReceiveTransition::Unchanged,
        }
    }

    pub(super) fn at(channel: u8, deadline: Duration) -> Self {
        Self {
            deadline: Some(deadline),
            ..Self::new(channel)
        }
    }

    pub(super) fn accepting_plaintext(mut self, id: u16) -> Self {
        self.plaintext_ids.push(id);
        self
    }

    pub(super) fn failing(mut self, operation: Operation) -> Self {
        self.fail_on = Some(operation);
        self
    }

    pub(super) fn with_output_on_open(mut self) -> Self {
        self.output_on_open = true;
        self
    }

    pub(super) fn with_output_on_receive(mut self) -> Self {
        self.output_on_receive = true;
        self
    }

    pub(super) fn before_discovery() -> Self {
        Self {
            discovery: DiscoveryTransition::Never,
            ..Self::new(0)
        }
    }

    pub(super) fn discovering_on_receive(mut self) -> Self {
        self.discovery = DiscoveryTransition::OnReceive;
        self
    }

    pub(super) fn stopping_on_command(mut self) -> Self {
        self.command_transition = CommandTransition::Shutdown;
        self
    }

    pub(super) fn closing_on_command(mut self) -> Self {
        self.command_transition = CommandTransition::Close;
        self
    }

    pub(super) fn ending_on_receive(mut self) -> Self {
        self.receive_transition = ReceiveTransition::Ended;
        self
    }

    fn fails(&self, operation: Operation) -> Result<(), TestServiceError> {
        if self.fail_on == Some(operation) {
            Err(TestServiceError)
        } else {
            Ok(())
        }
    }
}

impl Service for TestService {
    type Command = ServiceCommand;
    type Event = ServiceEvent;
    type Error = TestServiceError;

    fn opened(
        &mut self,
        _now: Duration,
        out: &mut Outbox<ServiceEvent>,
    ) -> Result<(), Self::Error> {
        out.emit(ServiceEvent::Opened(self.channel));
        if self.discovery == DiscoveryTransition::OnOpen {
            out.discovery_completed();
        }
        if self.output_on_open {
            out.send(100, vec![self.channel]);
            out.send_plaintext(11, vec![self.channel]);
        }
        self.fails(Operation::Open)
    }

    fn refused(&mut self, out: &mut Outbox<ServiceEvent>) {
        out.emit(ServiceEvent::Refused(self.channel));
    }

    fn receive(
        &mut self,
        message: &Message,
        _now: Duration,
        out: &mut Outbox<ServiceEvent>,
    ) -> Result<(), Self::Error> {
        out.emit(ServiceEvent::Received(
            self.channel,
            message.id(),
            message.body().to_vec(),
        ));
        if self.output_on_receive {
            out.send(77, vec![self.channel]);
        }
        if self.discovery == DiscoveryTransition::OnReceive
            && self.channel == 0
            && message.id() == 6
        {
            out.discovery_completed();
        }
        if self.receive_transition == ReceiveTransition::Ended
            && self.channel == 0
            && message.id() == 15
        {
            out.session_ended();
        }
        self.fails(Operation::Receive)
    }

    fn command(
        &mut self,
        command: ServiceCommand,
        _now: Duration,
        out: &mut Outbox<ServiceEvent>,
    ) -> Result<(), Self::Error> {
        out.emit(ServiceEvent::Command(self.channel, command.0));
        match self.command_transition {
            CommandTransition::Unchanged => {}
            CommandTransition::Shutdown => out.shutdown_requested(),
            CommandTransition::Close => out.close(),
        }
        self.fails(Operation::Command)
    }

    fn deadline(&self) -> Option<Duration> {
        self.deadline
    }

    fn advance(
        &mut self,
        _now: Duration,
        out: &mut Outbox<ServiceEvent>,
    ) -> Result<(), Self::Error> {
        self.deadline = None;
        out.emit(ServiceEvent::Advanced(self.channel));
        self.fails(Operation::Advance)
    }

    fn accepts_plaintext(&self, id: u16) -> bool {
        self.plaintext_ids.contains(&id)
    }
}

pub(super) enum Commandless {}

pub(super) struct CommandlessService;

impl Service for CommandlessService {
    type Command = Commandless;
    type Event = ServiceEvent;
    type Error = TestServiceError;

    fn opened(
        &mut self,
        _now: Duration,
        _out: &mut Outbox<ServiceEvent>,
    ) -> Result<(), Self::Error> {
        Ok(())
    }

    fn refused(&mut self, _out: &mut Outbox<ServiceEvent>) {}

    fn receive(
        &mut self,
        _message: &Message,
        _now: Duration,
        _out: &mut Outbox<ServiceEvent>,
    ) -> Result<(), Self::Error> {
        Ok(())
    }

    fn command(
        &mut self,
        command: Commandless,
        _now: Duration,
        _out: &mut Outbox<ServiceEvent>,
    ) -> Result<(), Self::Error> {
        match command {}
    }
}

pub(super) fn adapt_commandless(
    service: CommandlessService,
) -> impl Service<Command = SessionCommand, Event = SessionEvent, Error = TestServiceError> {
    ServiceAdapter::new(service, |_| None, SessionEvent, |error| error)
}

pub(super) type TestRouter = Router<SessionCommand, SessionEvent, TestServiceError>;

pub(super) fn adapt(
    service: TestService,
) -> impl Service<Command = SessionCommand, Event = SessionEvent, Error = TestServiceError> {
    ServiceAdapter::new(
        service,
        |command| match command {
            SessionCommand::Service(value) => Some(ServiceCommand(value)),
            SessionCommand::Commandless => None,
        },
        SessionEvent,
        |error| error,
    )
}

pub(super) fn router_with_control(
    control: TestService,
) -> TestResult<(TestRouter, ClientConnection)> {
    let (link, peer) = authenticated_link()?;
    Ok((Router::new(link, adapt(control), Duration::ZERO)?, peer))
}

pub(super) fn channel_id(number: u8) -> ChannelId {
    match ChannelId::advertised(u32::from(number)) {
        Some(channel) => channel,
        None => panic!("invalid test channel {number}"),
    }
}

pub(super) fn milliseconds(value: u64) -> Duration {
    Duration::from_millis(value)
}

pub(super) struct SentMessage {
    pub(super) channel: u8,
    pub(super) flags: u8,
    pub(super) id: u16,
    pub(super) body: Vec<u8>,
}

pub(super) fn sent_messages(
    router: &mut TestRouter,
    peer: &mut ClientConnection,
) -> TestResult<Vec<SentMessage>> {
    let output = router.take_output();
    let mut messages = Vec::new();
    for frame in decode_wire(&output) {
        let payload = if frame.flags & 0x08 == 0 {
            frame.payload
        } else {
            decrypt_records(peer, &frame.payload)?
        };
        assert!(payload.len() >= 2);
        messages.push(SentMessage {
            channel: frame.channel,
            flags: frame.flags,
            id: u16::from_be_bytes([payload[0], payload[1]]),
            body: payload[2..].to_vec(),
        });
    }
    Ok(messages)
}

pub(super) fn answer_open(
    router: &mut TestRouter,
    peer: &mut ClientConnection,
    channel: u8,
    body: &[u8],
) -> TestResult {
    let response = encrypted_control_message(peer, channel, 8, body)?;
    router.receive(&response, Duration::ZERO)?;
    Ok(())
}
