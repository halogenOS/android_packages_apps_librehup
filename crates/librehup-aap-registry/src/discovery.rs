// SPDX-License-Identifier: GPL-3.0-only
use std::any::Any;
use std::collections::BTreeSet;

use librehup_aap_protocol::{ChannelId, Offer, Router, Service};

use crate::{
    Command, CommandKind, Error, Event, Follower, OpenServices, Routes, ServiceCommand,
    ServiceEvent, adapt,
};

pub struct Discovery<'a, E> {
    router: &'a mut Router<Command, Event, E>,
    offers: &'a [Offer],
    claimed: BTreeSet<ChannelId>,
    projected_display: u32,
    reserved: Option<(ChannelId, Box<dyn Any + Send>)>,
    services: OpenServices<E>,
}

impl<'a, E: std::error::Error + 'static> Discovery<'a, E> {
    pub fn new(
        router: &'a mut Router<Command, Event, E>,
        offers: &'a [Offer],
        projected_display: u32,
        command_routes: Routes,
        reserved: (ChannelId, impl Any + Send),
    ) -> Self {
        let (channel, value) = reserved;
        Self {
            router,
            offers,
            claimed: BTreeSet::from([channel]),
            projected_display,
            reserved: Some((channel, Box::new(value))),
            services: OpenServices::new(command_routes),
        }
    }

    #[must_use]
    pub fn offers(&self) -> Vec<Offer> {
        self.offers
            .iter()
            .filter(|offer| !self.claimed.contains(&offer.channel))
            .cloned()
            .collect()
    }

    #[must_use]
    pub const fn projected_display(&self) -> u32 {
        self.projected_display
    }

    pub fn take_reserved<T: Any>(&mut self) -> Option<(ChannelId, T)> {
        let (channel, value) = self.reserved.take_if(|(_, value)| value.is::<T>())?;
        value.downcast().ok().map(|value| (channel, *value))
    }

    /// # Errors
    /// Fails when no registration lists the type of command or another service accepts it, or
    /// when another service claimed the channel or the request to open it cannot be sent.
    pub fn open<S>(&mut self, channel: ChannelId, service: S) -> Result<(), Error<E>>
    where
        S: Service + 'static,
        S::Command: ServiceCommand,
        S::Event: ServiceEvent,
        E: From<S::Error>,
    {
        self.services
            .routes
            .open(CommandKind::of::<S::Command>(), channel)?;
        self.router.register(channel, adapt(service, E::from))?;
        self.claimed.extend([channel]);
        Ok(())
    }

    /// # Errors
    /// Fails like [`Discovery::open`].
    pub fn open_offered<S>(
        &mut self,
        select: impl FnOnce(&[Offer]) -> Option<(ChannelId, S)>,
    ) -> Result<(), Error<E>>
    where
        S: Service + 'static,
        S::Command: ServiceCommand,
        S::Event: ServiceEvent,
        E: From<S::Error>,
    {
        select(&self.offers()).map_or(Ok(()), |(channel, service)| self.open(channel, service))
    }

    pub fn follow(&mut self, follower: impl Follower<E> + 'static) {
        self.services.followers.push(Box::new(follower));
    }

    #[must_use]
    pub fn into_services(self) -> OpenServices<E> {
        self.services
    }
}
