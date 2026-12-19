// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use librehup_aap_protocol::{ChannelId, Router, RouterError};

use crate::{Command, CommandKind, Error, Event, Route, Routes};

pub trait Follower<E>: Send {
    /// # Errors
    /// Returns an error that ends the session.
    fn follow(&mut self, event: &Event, context: &mut FollowContext<'_, E>)
    -> Result<(), Error<E>>;
}

pub struct FollowContext<'a, E> {
    router: &'a mut Router<Command, Event, E>,
    now: Duration,
}

impl<E: std::error::Error + 'static> FollowContext<'_, E> {
    /// # Errors
    /// Returns the failure of the router or of the service on `channel`.
    pub fn send(&mut self, channel: ChannelId, command: Command) -> Result<(), Error<E>> {
        match self.router.command(channel, command, self.now) {
            Err(RouterError::ChannelNotOpen(_) | RouterError::ChannelClosed(_)) => Ok(()),
            result => Ok(result?),
        }
    }
}

pub struct OpenServices<E> {
    pub(crate) routes: Routes,
    pub(crate) followers: Vec<Box<dyn Follower<E>>>,
}

impl<E: std::error::Error + 'static> OpenServices<E> {
    pub(crate) const fn new(routes: Routes) -> Self {
        Self {
            routes,
            followers: Vec::new(),
        }
    }

    #[must_use]
    pub fn route(&self, kind: CommandKind) -> Route {
        self.routes.route(kind)
    }

    /// # Errors
    /// Returns the first error of a follower.
    pub fn follow(
        &mut self,
        event: &Event,
        router: &mut Router<Command, Event, E>,
        now: Duration,
    ) -> Result<(), Error<E>> {
        let mut context = FollowContext { router, now };
        self.followers
            .iter_mut()
            .try_for_each(|follower| follower.follow(event, &mut context))
    }
}
