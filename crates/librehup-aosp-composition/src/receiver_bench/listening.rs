// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::os::fd::{AsRawFd, OwnedFd};
use std::os::unix::net::UnixStream;

use librehup_projection_api::{Transport, TransportId, TransportKind};
use librehup_usb_transport::AccessoryStream;
use rustix::process::Uid;

use super::ReceiverListening;
use super::admitting_listener::{
    AcceptError, AdmittingListener, Arrival, ListenerPanicked, StartError,
};
use crate::ReceiverBenchReport;
use crate::inbox::Inbox;
use crate::worker::WorkerMessage;

mod constants {
    include!(concat!(env!("OUT_DIR"), "/aosp_constants.rs"));
}

const SOCKET_NAME: &[u8] = b"librehup-receiver-bench";

pub(crate) struct ReceiverBench(Option<AdmittingListener>);

#[derive(Debug)]
pub enum ReceiverBenchFailure {
    Start(StartError),
    Accept(AcceptError),
    Stop(ListenerPanicked),
}

impl ReceiverBench {
    pub(crate) const fn new() -> Self {
        Self(None)
    }
}

impl ReceiverListening for ReceiverBench {
    fn start(
        &mut self,
        messages: &Inbox<WorkerMessage>,
        mut report: impl FnMut(ReceiverBenchReport) + Send + 'static,
    ) -> Result<(), ReceiverBenchFailure> {
        if self.0.as_ref().is_some_and(AdmittingListener::has_ended) {
            self.stop()?;
        }
        if self.0.is_none() {
            let messages = messages.clone();
            let admitted = vec![
                Uid::from_raw(constants::SHELL_UID),
                Uid::from_raw(constants::ROOT_UID),
            ];
            let listener =
                AdmittingListener::start(SOCKET_NAME, admitted, move |arrival| match arrival {
                    Arrival::Admitted(stream) => messages.post(forwarded(stream)),
                    Arrival::Rejected(uid) => {
                        report(ReceiverBenchReport::Rejected { uid: uid.as_raw() });
                    }
                    Arrival::Failed(error) => report(ReceiverBenchReport::Failed(
                        ReceiverBenchFailure::Accept(error),
                    )),
                })
                .map_err(ReceiverBenchFailure::Start)?;
            self.0 = Some(listener);
        }
        Ok(())
    }

    fn stop(&mut self) -> Result<(), ReceiverBenchFailure> {
        self.0
            .take()
            .map_or(Ok(()), AdmittingListener::stop)
            .map_err(ReceiverBenchFailure::Stop)
    }
}

fn forwarded(stream: UnixStream) -> WorkerMessage {
    WorkerMessage::Stream {
        transport: Transport::new(
            TransportId::new(format!("forwarded:{}", stream.as_raw_fd())),
            TransportKind::Forwarded,
        ),
        stream: AccessoryStream::from(OwnedFd::from(stream)),
    }
}

impl Display for ReceiverBenchFailure {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Start(_) => "cannot start the receiver bench",
            Self::Accept(_) => "cannot accept a forwarded receiver",
            Self::Stop(_) => "cannot stop the receiver bench",
        })
    }
}

impl StdError for ReceiverBenchFailure {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Start(error) => Some(error),
            Self::Accept(error) => Some(error),
            Self::Stop(error) => Some(error),
        }
    }
}
