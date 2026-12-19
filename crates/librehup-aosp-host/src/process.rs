// SPDX-License-Identifier: GPL-3.0-only
use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::io;
use std::sync::OnceLock;
use std::sync::mpsc::RecvError;

use crate::Handler;
use crate::actor::{ActorError, ProcessActor};

static PROCESS: OnceLock<Result<ProcessActor<Owners>, io::Error>> = OnceLock::new();

pub trait PlatformCall: Sized + Send + 'static {
    type Owner: Handler<Self> + Default + Send + 'static;
}

#[derive(Default)]
struct Owners(HashMap<TypeId, Box<dyn Any + Send>>);

impl Owners {
    fn owner<O: Default + Send + 'static>(&mut self) -> Option<&mut O> {
        self.0
            .entry(TypeId::of::<O>())
            .or_insert_with(|| Box::new(O::default()))
            .downcast_mut()
    }
}

type Output<C> = <<C as PlatformCall>::Owner as Handler<C>>::Output;
type Failure<C> = <<C as PlatformCall>::Owner as Handler<C>>::Error;

/// # Errors
/// Returns a process startup, delivery, or handler failure.
pub fn enter<C: PlatformCall>(call: C) -> Result<Output<C>, EntryError<Failure<C>>>
where
    Output<C>: Send + 'static,
    Failure<C>: Send + 'static,
{
    process()
        .map_err(EntryError::Start)?
        .run(
            move |owners: &mut Owners| -> Option<Result<Output<C>, Failure<C>>> {
                owners.owner::<C::Owner>().map(|owner| owner.handle(call))
            },
        )
        .map_err(EntryError::from)?
        .ok_or(EntryError::OwnerMismatch)?
        .map_err(EntryError::Process)
}

fn process() -> Result<&'static ProcessActor<Owners>, &'static io::Error> {
    PROCESS
        .get_or_init(|| ProcessActor::start(Owners::default()))
        .as_ref()
}

#[derive(Debug)]
pub enum EntryError<E> {
    Start(&'static io::Error),
    ActorStopped,
    Reply(RecvError),
    OwnerMismatch,
    Process(E),
    #[cfg(target_os = "android")]
    Jni(jni::errors::Error),
}

impl<E> From<ActorError> for EntryError<E> {
    fn from(error: ActorError) -> Self {
        match error {
            ActorError::Stopped => Self::ActorStopped,
            ActorError::Reply(error) => Self::Reply(error),
        }
    }
}

impl<E> Display for EntryError<E> {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Start(_) => "cannot start the Rust process actor",
            Self::ActorStopped => "the Rust process actor stopped before accepting the call",
            Self::Reply(_) => "the Rust process actor ended the call without a reply",
            Self::OwnerMismatch => "the Rust process contains a different handler for this call",
            Self::Process(_) => "the Rust process rejected the call",
            #[cfg(target_os = "android")]
            Self::Jni(_) => "the native entry could not use JNI",
        })
    }
}

impl<E: StdError + 'static> StdError for EntryError<E> {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Start(error) => Some(error),
            Self::Reply(error) => Some(error),
            Self::Process(error) => Some(error),
            #[cfg(target_os = "android")]
            Self::Jni(error) => Some(error),
            Self::ActorStopped | Self::OwnerMismatch => None,
        }
    }
}

#[cfg(target_os = "android")]
impl<E: StdError + 'static> librehup_jni_boundary::JavaFailure for EntryError<E> {}

#[cfg(target_os = "android")]
impl<E> From<jni::errors::Error> for EntryError<E> {
    fn from(error: jni::errors::Error) -> Self {
        Self::Jni(error)
    }
}

#[cfg(test)]
mod tests {
    use std::convert::Infallible;

    use super::{EntryError, PlatformCall, enter};
    use crate::Handler;

    #[derive(Default)]
    struct Counter(u32);

    struct Increment;
    struct Read;

    impl PlatformCall for Increment {
        type Owner = Counter;
    }

    impl PlatformCall for Read {
        type Owner = Counter;
    }

    impl Handler<Increment> for Counter {
        type Output = ();
        type Error = Infallible;

        fn handle(&mut self, _call: Increment) -> Result<Self::Output, Self::Error> {
            self.0 += 1;
            Ok(())
        }
    }

    impl Handler<Read> for Counter {
        type Output = u32;
        type Error = Infallible;

        fn handle(&mut self, _call: Read) -> Result<Self::Output, Self::Error> {
            Ok(self.0)
        }
    }

    #[derive(Default)]
    struct Refusing;

    struct Refused;

    #[derive(Debug, PartialEq, Eq)]
    struct Refusal;

    impl PlatformCall for Refused {
        type Owner = Refusing;
    }

    impl Handler<Refused> for Refusing {
        type Output = ();
        type Error = Refusal;

        fn handle(&mut self, _call: Refused) -> Result<Self::Output, Self::Error> {
            Err(Refusal)
        }
    }

    #[test]
    fn calls_with_one_owner_share_its_state() {
        assert!(enter(Increment).is_ok());
        assert!(enter(Increment).is_ok());

        assert!(matches!(enter(Read), Ok(2)));
    }

    #[test]
    fn returns_the_owners_typed_failure() {
        assert!(matches!(enter(Refused), Err(EntryError::Process(Refusal))));
    }
}
