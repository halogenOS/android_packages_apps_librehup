// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;

use librehup_aap_control::{Control, Error as ControlError, Event as ControlEvent};
use librehup_aap_protocol::{Router, Service, ServiceAdapter};
use librehup_aap_registry::{Command, Event, ServiceEvent};

pub(crate) type SessionRouter<E> = Router<Command, Event, E>;

#[derive(Debug)]
pub(crate) struct ControlReport(pub(crate) ControlEvent);

impl ServiceEvent for ControlReport {}

pub(crate) fn control<R, E>(
    service: Control<R>,
) -> impl Service<Command = Command, Event = Event, Error = E>
where
    R: FnMut() -> u64 + Send + 'static,
    E: From<ControlError> + StdError + 'static,
{
    ServiceAdapter::new(
        service,
        Command::into_inner,
        |event| Event::new(ControlReport(event)),
        E::from,
    )
}
