// SPDX-License-Identifier: GPL-3.0-only
use std::any::{Any, TypeId};
use std::cmp::Ordering;
use std::fmt::{Debug, Display, Formatter};

use librehup_aap_protocol::{Service, ServiceAdapter};

pub trait ServiceCommand: Any + Debug + Send + Sync {
    const SERVICE: &'static str;
}

pub trait ServiceEvent: Any + Debug + Send + Sync {}

trait Payload: Any + Debug + Send + Sync {}

impl<T: Any + Debug + Send + Sync> Payload for T {}

#[derive(Debug)]
pub struct Command {
    kind: CommandKind,
    payload: Box<dyn Payload>,
}

impl Command {
    pub fn new<T: ServiceCommand>(command: T) -> Self {
        Self {
            kind: CommandKind::of::<T>(),
            payload: Box::new(command),
        }
    }

    #[must_use]
    pub fn get<T: ServiceCommand>(&self) -> Option<&T> {
        let payload: &dyn Any = &*self.payload;
        payload.downcast_ref()
    }

    #[must_use]
    pub fn into_inner<T: ServiceCommand>(self) -> Option<T> {
        let payload: Box<dyn Any> = self.payload;
        payload.downcast().ok().map(|command| *command)
    }

    #[must_use]
    pub const fn kind(&self) -> CommandKind {
        self.kind
    }
}

#[derive(Clone, Copy, Debug)]
pub struct CommandKind {
    id: TypeId,
    service: &'static str,
}

impl CommandKind {
    #[must_use]
    pub fn of<T: ServiceCommand>() -> Self {
        Self {
            id: TypeId::of::<T>(),
            service: T::SERVICE,
        }
    }
}

impl PartialEq for CommandKind {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for CommandKind {}

impl PartialOrd for CommandKind {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for CommandKind {
    fn cmp(&self, other: &Self) -> Ordering {
        self.id.cmp(&other.id)
    }
}

impl Display for CommandKind {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.service)
    }
}

#[derive(Debug)]
pub struct Event(Box<dyn Payload>);

impl Event {
    pub fn new<T: ServiceEvent>(event: T) -> Self {
        Self(Box::new(event))
    }

    #[must_use]
    pub fn get<T: ServiceEvent>(&self) -> Option<&T> {
        let payload: &dyn Any = &*self.0;
        payload.downcast_ref()
    }
}

pub fn adapt<S, E>(
    service: S,
    map_error: impl Fn(S::Error) -> E + Send,
) -> impl Service<Command = Command, Event = Event, Error = E>
where
    S: Service,
    S::Command: ServiceCommand,
    S::Event: ServiceEvent,
    E: std::error::Error + 'static,
{
    ServiceAdapter::new(service, Command::into_inner, Event::new, map_error)
}
