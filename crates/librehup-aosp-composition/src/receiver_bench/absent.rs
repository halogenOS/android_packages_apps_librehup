// SPDX-License-Identifier: GPL-3.0-only
use std::convert::Infallible;
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};

use super::ReceiverListening;
use crate::ReceiverBenchReport;
use crate::inbox::Inbox;
use crate::worker::WorkerMessage;

pub(crate) struct ReceiverBench;

#[derive(Debug)]
pub struct ReceiverBenchFailure(Infallible);

impl ReceiverBench {
    pub(crate) const fn new() -> Self {
        Self
    }
}

impl ReceiverListening for ReceiverBench {
    fn start(
        &mut self,
        _messages: &Inbox<WorkerMessage>,
        _report: impl FnMut(ReceiverBenchReport) + Send + 'static,
    ) -> Result<(), ReceiverBenchFailure> {
        Ok(())
    }

    fn stop(&mut self) -> Result<(), ReceiverBenchFailure> {
        Ok(())
    }
}

impl Display for ReceiverBenchFailure {
    fn fmt(&self, _formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self.0 {}
    }
}

impl StdError for ReceiverBenchFailure {}
