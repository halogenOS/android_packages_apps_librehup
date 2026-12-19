// SPDX-License-Identifier: GPL-3.0-only
use librehup_aap_protocol::{ChannelId, Offer, Service};

use crate::{CommandKind, Discovery, Error, Routes, ServiceCommand, ServiceEvent};

pub trait Registration<E>: Send {
    fn commands(&self) -> Vec<CommandKind>;

    /// # Errors
    /// Returns an error that ends the session when a channel fails to open.
    fn open(&mut self, discovery: &mut Discovery<'_, E>) -> Result<(), Error<E>>;
}

pub struct Registrations<E> {
    registrations: Vec<Box<dyn Registration<E>>>,
}

impl<E> Default for Registrations<E> {
    fn default() -> Self {
        Self {
            registrations: Vec::new(),
        }
    }
}

impl<E: 'static> Registrations<E> {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn then(mut self, registration: impl Registration<E> + 'static) -> Self {
        self.registrations.push(Box::new(registration));
        self
    }

    #[must_use]
    pub fn then_offered<S>(self, select: fn(&[Offer]) -> Option<(ChannelId, S)>) -> Self
    where
        S: Service + 'static,
        S::Command: ServiceCommand,
        S::Event: ServiceEvent,
        E: From<S::Error> + std::error::Error,
    {
        self.then(Offered { select })
    }

    /// # Errors
    /// Returns the first type of command accepted twice.
    pub fn routes(
        &self,
        open: impl IntoIterator<Item = (CommandKind, ChannelId)>,
    ) -> Result<Routes, CommandKind> {
        Routes::new(
            open,
            self.registrations
                .iter()
                .flat_map(|registration| registration.commands()),
        )
    }

    /// # Errors
    /// Returns the first error of a registration.
    pub fn open(&mut self, discovery: &mut Discovery<'_, E>) -> Result<(), Error<E>> {
        self.registrations
            .iter_mut()
            .try_for_each(|registration| registration.open(discovery))
    }
}

struct Offered<S> {
    select: fn(&[Offer]) -> Option<(ChannelId, S)>,
}

impl<S, E> Registration<E> for Offered<S>
where
    S: Service + 'static,
    S::Command: ServiceCommand,
    S::Event: ServiceEvent,
    E: From<S::Error> + std::error::Error + 'static,
{
    fn commands(&self) -> Vec<CommandKind> {
        vec![CommandKind::of::<S::Command>()]
    }

    fn open(&mut self, discovery: &mut Discovery<'_, E>) -> Result<(), Error<E>> {
        discovery.open_offered(self.select)
    }
}
