// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::time::Duration;

use librehup_aap_control::Error as ControlError;
use librehup_aap_session::{
    Command, CommandError, CommandReply, Event, Failure, Session, VideoCodec,
};
use librehup_projection_api::ProjectionSession;

use crate::SessionEnd;

pub trait SessionPort {
    type Error;

    /// # Errors
    /// Returns the failure that ends the session.
    fn receive(&mut self, bytes: &[u8], now: Duration) -> Result<(), Failure<Self::Error>>;

    /// # Errors
    /// Returns the failure produced by a due deadline.
    fn advance(&mut self, now: Duration) -> Result<(), Failure<Self::Error>>;

    /// # Errors
    /// Returns a command rejection or session failure.
    fn command(
        &mut self,
        command: Command,
        now: Duration,
    ) -> Result<CommandReply, CommandError<Self::Error>>;

    /// # Errors
    /// Returns a shutdown rejection or session failure.
    fn shutdown(&mut self, now: Duration) -> Result<(), CommandError<Self::Error>>;

    #[must_use]
    fn next_deadline(&self) -> Option<Duration>;

    fn take_output(&mut self) -> Vec<u8>;

    #[must_use]
    fn take_events(&mut self) -> Vec<Event>;

    #[must_use]
    fn video_codec(&self) -> Option<VideoCodec>;
}

impl<P, E> SessionPort for Session<P, E>
where
    P: ProjectionSession<Failure = Failure<E>>,
    E: From<ControlError> + StdError + 'static,
{
    type Error = E;

    fn receive(&mut self, bytes: &[u8], now: Duration) -> Result<(), Failure<Self::Error>> {
        Self::receive(self, bytes, now)
    }

    fn advance(&mut self, now: Duration) -> Result<(), Failure<Self::Error>> {
        Self::advance(self, now)
    }

    fn command(
        &mut self,
        command: Command,
        now: Duration,
    ) -> Result<CommandReply, CommandError<Self::Error>> {
        Self::command(self, command, now)
    }

    fn shutdown(&mut self, now: Duration) -> Result<(), CommandError<Self::Error>> {
        Self::shutdown(self, now)
    }

    fn next_deadline(&self) -> Option<Duration> {
        Self::next_deadline(self)
    }

    fn take_output(&mut self) -> Vec<u8> {
        Self::take_output(self)
    }

    fn take_events(&mut self) -> Vec<Event> {
        Self::take_events(self)
    }

    fn video_codec(&self) -> Option<VideoCodec> {
        Self::video_codec(self)
    }
}

pub(crate) fn session_end(events: &[Event]) -> Option<SessionEnd> {
    events
        .iter()
        .find_map(|event| event.get::<SessionEnd>().copied())
}
