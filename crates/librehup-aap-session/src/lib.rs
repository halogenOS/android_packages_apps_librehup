// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

mod discovery;
mod error;
mod service;
mod state;
#[cfg(test)]
mod tests;
mod types;
mod vehicle;
mod video;

use std::error::Error as StdError;
use std::time::Duration;

use librehup_aap_control::{
    AudioFocusReleased, Command as ControlCommand, Control, Error as ControlError,
    Event as ControlEvent, SessionEnd,
};
use librehup_aap_media::VideoEvent;
use librehup_aap_protocol::{
    ChannelId, Identity, ReceiveStatus, Router, RouterError, Setup, SetupEvent,
};
use librehup_projection_api::{ConnectionState, ProjectionSession, SessionId};

pub use error::{CommandError, ConfigError, Error, Failure};
pub use librehup_aap_media::{VideoCodec, VideoOffer, Writability};
pub use librehup_aap_registry::{Command, CommandKind, Event, Registrations};
pub use types::{Authenticated, CommandReply, Config};
pub use vehicle::vehicle_video;
pub use video::VideoFailure;

use service::ControlReport;
use state::{Phase, Running, Services, SetupPhase, not_ready};

pub struct Session<P, E> {
    phase: Phase<E>,
    projection: P,
    projection_id: SessionId,
    events: Vec<Event>,
    ended_output: Vec<u8>,
}

impl<P, E> Session<P, E>
where
    P: ProjectionSession<Failure = Failure<E>>,
    E: From<ControlError> + StdError + 'static,
{
    /// # Errors
    /// Returns a typed failure when TLS setup cannot start or the projection rejects it.
    pub fn new(
        identity: &Identity,
        config: Config<E>,
        mut projection: P,
        projection_id: SessionId,
        random: impl FnMut() -> u64 + Send + 'static,
    ) -> Result<Self, Failure<E>> {
        let setup = match Setup::new(identity) {
            Ok(setup) => setup,
            Err(error) => {
                let failure = Failure::new(error.into());
                return Err(record_failure(&mut projection, projection_id, failure));
            }
        };
        Ok(Self {
            phase: Phase::Setup(Box::new(SetupPhase {
                setup,
                device_name: config.device_name,
                installation_id: config.installation_id,
                encodable_video: config.encodable_video,
                registrations: config.registrations,
                routes: config.routes,
                random: Box::new(random),
            })),
            projection,
            projection_id,
            events: Vec::new(),
            ended_output: Vec::new(),
        })
    }

    /// # Errors
    /// Returns the typed failure that ended the session.
    pub fn receive(&mut self, bytes: &[u8], now: Duration) -> Result<(), Failure<E>> {
        let result = self.receive_inner(bytes, now);
        result.map_err(|error| self.fail(error))
    }

    /// # Errors
    /// Returns the typed failure produced by a due service deadline.
    pub fn advance(&mut self, now: Duration) -> Result<(), Failure<E>> {
        let result = self.advance_inner(now);
        result.map_err(|error| self.fail(error))
    }

    /// # Errors
    /// Rejects commands for unavailable or unopened services and returns session failures.
    pub fn command(
        &mut self,
        command: Command,
        now: Duration,
    ) -> Result<CommandReply, CommandError<E>> {
        self.handle_command(command, now)?;
        Ok(CommandReply {
            video: self.video_writability(),
        })
    }

    fn video_writability(&self) -> Writability {
        match &self.phase {
            Phase::Running(running) => running.writability,
            Phase::Setup(_) | Phase::Ended => Writability::Stopped,
        }
    }

    /// # Errors
    /// Rejects a shutdown of an ended session and returns session failures.
    pub fn shutdown(&mut self, now: Duration) -> Result<(), CommandError<E>> {
        match &self.phase {
            Phase::Ended => Err(CommandError::SessionEnded),
            Phase::Setup(_) => {
                self.finish_cleanly()
                    .map_err(|error| CommandError::Failed(self.fail(error)))?;
                self.events.push(Event::new(SessionEnd::LocalRequest));
                Ok(())
            }
            Phase::Running(_) => self.send(
                ChannelId::CONTROL,
                Command::new(ControlCommand::Shutdown),
                now,
            ),
        }
    }

    fn handle_command(&mut self, command: Command, now: Duration) -> Result<(), CommandError<E>> {
        let kind = command.kind();
        let channel = match &self.phase {
            Phase::Ended => Err(CommandError::SessionEnded),
            Phase::Setup(setup) => Err(not_ready(&setup.routes, kind)),
            Phase::Running(running) => running.services.channel(kind),
        }?;
        self.send(channel, command, now)
    }

    fn send(
        &mut self,
        channel: ChannelId,
        command: Command,
        now: Duration,
    ) -> Result<(), CommandError<E>> {
        let kind = command.kind();
        let Phase::Running(running) = &mut self.phase else {
            return Err(CommandError::SessionEnded);
        };
        match running.router.command(channel, command, now) {
            Ok(()) => self
                .process_service_events(now)
                .map_err(|error| CommandError::Failed(self.fail(error))),
            Err(RouterError::ChannelNotOpen(_)) => Err(CommandError::ServiceNotReady(kind)),
            Err(RouterError::UnknownChannel(_) | RouterError::ChannelClosed(_)) => {
                Err(CommandError::ServiceUnavailable(kind))
            }
            Err(error) => Err(CommandError::Failed(self.fail(error.into()))),
        }
    }

    #[must_use]
    pub fn next_deadline(&self) -> Option<Duration> {
        match &self.phase {
            Phase::Running(running) => running.router.next_deadline(),
            Phase::Setup(_) | Phase::Ended => None,
        }
    }

    pub fn take_output(&mut self) -> Vec<u8> {
        match &mut self.phase {
            Phase::Setup(setup) => setup.setup.take_output(),
            Phase::Running(running) => running.router.take_output(),
            Phase::Ended => std::mem::take(&mut self.ended_output),
        }
    }

    #[must_use]
    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    #[must_use]
    pub const fn projection(&self) -> &P {
        &self.projection
    }

    #[must_use]
    pub fn video_codec(&self) -> Option<VideoCodec> {
        match &self.phase {
            Phase::Running(running) => match &running.services {
                Services::Open { codec, .. } => Some(*codec),
                Services::Awaiting { .. } => None,
            },
            Phase::Setup(_) | Phase::Ended => None,
        }
    }

    fn advance_inner(&mut self, now: Duration) -> Result<(), Error<E>> {
        let result = match &mut self.phase {
            Phase::Running(running) => running.router.advance(now),
            Phase::Setup(_) | Phase::Ended => return Ok(()),
        };
        self.finish_router_operation(result, now)
    }

    fn receive_inner(&mut self, bytes: &[u8], now: Duration) -> Result<(), Error<E>> {
        let ready = match &mut self.phase {
            Phase::Ended => return Ok(()),
            Phase::Running(_) => return self.receive_running(bytes, now),
            Phase::Setup(setup) => setup
                .setup
                .receive(bytes)?
                .contains(&SetupEvent::ReadyForDiscovery),
        };
        if ready {
            self.start_router(now)?;
        }
        Ok(())
    }

    fn receive_running(&mut self, bytes: &[u8], now: Duration) -> Result<(), Error<E>> {
        let mut input = bytes;
        loop {
            let result = match &mut self.phase {
                Phase::Running(running) => running.router.receive_next(input, now),
                Phase::Setup(_) | Phase::Ended => return Ok(()),
            };
            match result {
                Ok(ReceiveStatus::MessageDispatched) => {
                    input = &[];
                    self.process_service_events(now)?;
                }
                Ok(ReceiveStatus::WaitingForInput | ReceiveStatus::SessionEnded) => return Ok(()),
                Err(error) => return self.finish_router_operation(Err(error), now),
            }
        }
    }

    fn start_router(&mut self, now: Duration) -> Result<(), Error<E>> {
        let setup_phase = match std::mem::replace(&mut self.phase, Phase::Ended) {
            Phase::Setup(setup) => setup,
            phase => {
                self.phase = phase;
                return Err(Error::AuthenticationIncomplete);
            }
        };
        let SetupPhase {
            setup,
            device_name,
            installation_id,
            encodable_video,
            registrations,
            routes,
            random,
        } = *setup_phase;
        let authenticated = match setup.into_authenticated() {
            Ok(authenticated) => authenticated,
            Err(setup) => {
                self.phase = Phase::Setup(Box::new(SetupPhase {
                    setup: *setup,
                    device_name,
                    installation_id,
                    encodable_video,
                    registrations,
                    routes,
                    random,
                }));
                return Err(Error::AuthenticationIncomplete);
            }
        };
        let control = Control::new(device_name, installation_id, random);
        let router = Router::new(authenticated.into_link(), service::control(control), now)?;
        self.phase = Phase::Running(Box::new(Running {
            router,
            writability: Writability::Stopped,
            services: Services::Awaiting {
                encodable_video,
                registrations,
                routes,
            },
        }));
        self.events.push(Event::new(Authenticated));
        self.receive_running(&[], now)
    }

    fn finish_router_operation(
        &mut self,
        result: Result<(), RouterError<E>>,
        now: Duration,
    ) -> Result<(), Error<E>> {
        let events = self.process_service_events(now);
        match (result, events) {
            (Err(error), _) => Err(error.into()),
            (Ok(()), Err(error)) => Err(error),
            (Ok(()), Ok(())) => Ok(()),
        }
    }

    fn process_service_events(&mut self, now: Duration) -> Result<(), Error<E>> {
        loop {
            let events = match &mut self.phase {
                Phase::Running(running) => running.router.take_events(),
                Phase::Setup(_) | Phase::Ended => return Ok(()),
            };
            if events.is_empty() {
                return Ok(());
            }
            for event in events {
                self.process_service_event(event, now)?;
                if matches!(self.phase, Phase::Ended) {
                    return Ok(());
                }
            }
        }
    }

    fn process_service_event(&mut self, event: Event, now: Duration) -> Result<(), Error<E>> {
        if let Some(ControlReport(control)) = event.get::<ControlReport>() {
            return self.process_control_event(control, now);
        }
        self.record_video(&event)?;
        self.publish(event, now)
    }

    fn record_video(&mut self, event: &Event) -> Result<(), Error<E>> {
        match event.get::<VideoEvent>() {
            Some(VideoEvent::OpenRefused) => Err(Error::Video(VideoFailure::OpenRefused)),
            Some(&VideoEvent::WritabilityChanged(writability)) => {
                if let Phase::Running(running) = &mut self.phase {
                    running.writability = writability;
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn publish(&mut self, event: Event, now: Duration) -> Result<(), Error<E>> {
        if let Phase::Running(running) = &mut self.phase
            && let Services::Open { services, .. } = &mut running.services
        {
            services.follow(&event, &mut running.router, now)?;
        }
        if matches!(
            event.get::<VideoEvent>(),
            Some(VideoEvent::WritabilityChanged(Writability::Writable))
        ) && !matches!(self.projection.state(), ConnectionState::Projecting { .. })
        {
            self.projection
                .projecting(self.projection_id)
                .map_err(Error::Projection)?;
        }
        self.events.push(event);
        Ok(())
    }

    fn process_control_event(
        &mut self,
        event: &ControlEvent,
        now: Duration,
    ) -> Result<(), Error<E>> {
        match event {
            ControlEvent::Discovered { offers, vehicle } => {
                let Phase::Running(running) = &mut self.phase else {
                    return Err(Error::AuthenticationIncomplete);
                };
                discovery::discover(running, offers, now)?;
                self.publish(Event::new(vehicle.clone()), now)
            }
            ControlEvent::AudioFocus(focus) => self.publish(Event::new(*focus), now),
            ControlEvent::AudioFocusReleased => self.publish(Event::new(AudioFocusReleased), now),
            ControlEvent::NavigationFocus(focus) => self.publish(Event::new(*focus), now),
            ControlEvent::SessionEnded(cause) => {
                self.finish_cleanly()?;
                self.publish(Event::new(*cause), now)
            }
        }
    }

    fn finish_cleanly(&mut self) -> Result<(), Error<E>> {
        self.projection
            .stop(self.projection_id)
            .map_err(Error::Projection)?;
        self.end_phase();
        Ok(())
    }

    fn end_phase(&mut self) {
        match std::mem::replace(&mut self.phase, Phase::Ended) {
            Phase::Running(mut running) => self.ended_output = running.router.take_output(),
            Phase::Setup(mut setup) => self.ended_output = setup.setup.take_output(),
            Phase::Ended => {}
        }
    }

    fn fail(&mut self, error: Error<E>) -> Failure<E> {
        self.end_phase();
        record_failure(
            &mut self.projection,
            self.projection_id,
            Failure::new(error),
        )
    }
}

fn record_failure<P, E>(
    projection: &mut P,
    projection_id: SessionId,
    failure: Failure<E>,
) -> Failure<E>
where
    P: ProjectionSession<Failure = Failure<E>>,
{
    match projection.fail(projection_id, failure.clone()) {
        Ok(()) => failure,
        Err(refusal) => Failure::new(Error::FailureReport { failure, refusal }),
    }
}
