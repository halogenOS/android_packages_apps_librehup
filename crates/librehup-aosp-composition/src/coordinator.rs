// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeSet;
use std::error::Error;
use std::fmt::{Display, Formatter};

use librehup_aosp_permissions::Permission;
use librehup_projection_api::{SessionId, Transport, TransportId, TransportKind};
use librehup_wireless_transport::BluetoothAddress;

pub(crate) trait Platform {
    type Error;

    fn missing_grants(
        &mut self,
        required: &BTreeSet<Permission>,
    ) -> Result<BTreeSet<Permission>, Self::Error>;
    fn start_service(&mut self) -> Result<(), ServiceStartError<Self::Error>>;
    fn stop_service(&mut self) -> Result<(), Self::Error>;
    fn stop_session(&mut self, id: SessionId) -> Result<(), Self::Error>;
}

pub(crate) struct Coordinator {
    last_session: u64,
    operation: Option<Operation>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum Operation {
    WirelessWait { transport: Transport },
    AwaitingConsent { id: SessionId, transport: Transport },
    Session { id: SessionId, transport: Transport },
    WaitSession { id: SessionId, transport: Transport },
}

impl Operation {
    fn id(&self) -> Option<SessionId> {
        match self {
            Self::AwaitingConsent { id, .. }
            | Self::Session { id, .. }
            | Self::WaitSession { id, .. } => Some(*id),
            Self::WirelessWait { .. } => None,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct WirelessSession {
    pub(crate) id: SessionId,
    pub(crate) transport: Transport,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum StopOutcome {
    Idle,
    WaitEnded,
    ConsentCancelled,
    SessionStopping(SessionId),
}

#[derive(Debug)]
pub(crate) enum StartError<E> {
    OperationActive,
    SessionIdsExhausted,
    Platform(E),
}

#[derive(Debug)]
pub(crate) enum WaitStartError<E> {
    OperationActive,
    MissingPermissions,
    BackgroundStartRefused(E),
    Platform(E),
}

#[derive(Debug)]
pub(crate) enum ServiceStartError<E> {
    NotAllowedInBackground(E),
    Failed(E),
}

impl<E> ServiceStartError<E> {
    fn into_failure(self) -> E {
        match self {
            Self::NotAllowedInBackground(error) | Self::Failed(error) => error,
        }
    }
}

impl<E> From<ServiceStartError<E>> for WaitStartError<E> {
    fn from(error: ServiceStartError<E>) -> Self {
        match error {
            ServiceStartError::NotAllowedInBackground(error) => Self::BackgroundStartRefused(error),
            ServiceStartError::Failed(error) => Self::Platform(error),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct SessionIdsExhausted;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConsentError {
    NoActiveOperation,
    WrongOperation,
    UnexpectedSession {
        current: SessionId,
        received: SessionId,
    },
}

impl Display for ConsentError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoActiveOperation => formatter.write_str("no connection waits for consent"),
            Self::WrongOperation => {
                formatter.write_str("the running connection does not wait for consent")
            }
            Self::UnexpectedSession { current, received } => write!(
                formatter,
                "consent arrived for session {} while session {} waits for it",
                received.as_u64(),
                current.as_u64()
            ),
        }
    }
}

impl Error for ConsentError {}

impl Coordinator {
    pub(crate) const fn new() -> Self {
        Self {
            last_session: 0,
            operation: None,
        }
    }

    pub(crate) fn accessory<P: Platform>(
        &mut self,
        transport: Transport,
        platform: &mut P,
    ) -> Result<SessionId, StartError<P::Error>> {
        self.require_idle()?;
        let id = self
            .next_session()
            .map_err(|_| StartError::SessionIdsExhausted)?;
        platform
            .start_service()
            .map_err(|error| StartError::Platform(error.into_failure()))?;
        self.operation = Some(Operation::AwaitingConsent { id, transport });
        Ok(id)
    }

    pub(crate) fn start_wait<P: Platform>(
        &mut self,
        vehicle: &BluetoothAddress,
        platform: &mut P,
    ) -> Result<(), WaitStartError<P::Error>> {
        if self.is_waiting() {
            return Ok(());
        }
        if self.operation.is_some() {
            return Err(WaitStartError::OperationActive);
        }
        let missing = platform
            .missing_grants(&BTreeSet::from(Permission::NEARBY_DEVICES))
            .map_err(WaitStartError::Platform)?;
        if !missing.is_empty() {
            return Err(WaitStartError::MissingPermissions);
        }
        platform.start_service()?;
        self.operation = Some(Operation::WirelessWait {
            transport: Transport::new(
                TransportId::new(format!("wireless:{}", vehicle.as_str())),
                TransportKind::Wireless,
            ),
        });
        Ok(())
    }

    pub(crate) fn consent(&mut self, received: SessionId) -> Result<Transport, ConsentError> {
        let Some(operation) = &self.operation else {
            return Err(ConsentError::NoActiveOperation);
        };
        let Operation::AwaitingConsent { id, .. } = operation else {
            return Err(ConsentError::WrongOperation);
        };
        if *id != received {
            return Err(ConsentError::UnexpectedSession {
                current: *id,
                received,
            });
        }
        let Some(Operation::AwaitingConsent { id, transport }) = self.operation.take() else {
            return Err(ConsentError::WrongOperation);
        };
        self.operation = Some(Operation::Session {
            id,
            transport: transport.clone(),
        });
        Ok(transport)
    }

    pub(crate) fn wait_connected(
        &mut self,
    ) -> Result<Option<WirelessSession>, SessionIdsExhausted> {
        if !self.is_waiting() {
            return Ok(None);
        }
        let id = self.next_session()?;
        let Some(Operation::WirelessWait { transport }) = self.operation.take() else {
            return Ok(None);
        };
        self.operation = Some(Operation::WaitSession {
            id,
            transport: transport.clone(),
        });
        Ok(Some(WirelessSession { id, transport }))
    }

    pub(crate) fn wait_ended<P: Platform>(&mut self, platform: &mut P) -> Result<bool, P::Error> {
        if !self.is_waiting() {
            self.detach_wait_session();
            return Ok(false);
        }
        self.operation = None;
        platform.stop_service()?;
        Ok(true)
    }

    fn detach_wait_session(&mut self) {
        if let Some(Operation::WaitSession { id, transport }) = &self.operation {
            self.operation = Some(Operation::Session {
                id: *id,
                transport: transport.clone(),
            });
        }
    }

    pub(crate) fn session_finished<P: Platform>(
        &mut self,
        received: SessionId,
        platform: &mut P,
    ) -> Result<bool, P::Error> {
        if self.operation.as_ref().and_then(Operation::id) != Some(received) {
            return Ok(false);
        }
        if let Some(Operation::WaitSession { transport, .. }) = self.operation.take() {
            self.operation = Some(Operation::WirelessWait { transport });
            return Ok(true);
        }
        platform.stop_service()?;
        Ok(true)
    }

    pub(crate) fn stop<P: Platform>(&mut self, platform: &mut P) -> Result<StopOutcome, P::Error> {
        self.detach_wait_session();
        let Some(operation) = self.operation.clone() else {
            return Ok(StopOutcome::Idle);
        };
        match operation {
            Operation::WirelessWait { .. } => {
                self.operation = None;
                platform.stop_service()?;
                Ok(StopOutcome::WaitEnded)
            }
            Operation::AwaitingConsent { .. } => {
                self.operation = None;
                platform.stop_service()?;
                Ok(StopOutcome::ConsentCancelled)
            }
            Operation::Session { id, .. } | Operation::WaitSession { id, .. } => {
                platform.stop_session(id)?;
                Ok(StopOutcome::SessionStopping(id))
            }
        }
    }

    pub(crate) const fn is_waiting(&self) -> bool {
        matches!(self.operation, Some(Operation::WirelessWait { .. }))
    }

    fn require_idle<E>(&self) -> Result<(), StartError<E>> {
        if self.operation.is_some() {
            Err(StartError::OperationActive)
        } else {
            Ok(())
        }
    }

    fn next_session(&mut self) -> Result<SessionId, SessionIdsExhausted> {
        self.last_session = self
            .last_session
            .checked_add(1)
            .ok_or(SessionIdsExhausted)?;
        Ok(SessionId::new(self.last_session))
    }
}

#[cfg(test)]
mod tests;
