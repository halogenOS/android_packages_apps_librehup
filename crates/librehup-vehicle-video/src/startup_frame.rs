// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use librehup_aap_media::{VideoCommand, Writability};

use crate::{EncodedOutput, Sent};

pub trait StartupFrameEncoder {
    type Error;

    /// # Errors
    /// Returns the platform failure to encode the startup frame.
    fn encode_startup_frame(
        &mut self,
        timestamp: Duration,
    ) -> Result<Vec<EncodedOutput>, Self::Error>;
}

pub trait StartupFrameSink {
    type Error;

    /// # Errors
    /// Returns the transport failure to send.
    fn send(&mut self, command: VideoCommand) -> Result<Sent, Self::Error>;
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum StartupFrameOutcome<E> {
    Skipped,
    FailedToEncode(E),
    SessionEnded,
    Emitted {
        sent_packets: usize,
        writability: Writability,
        pending: Vec<EncodedOutput>,
    },
}

/// # Errors
/// Returns transport send failures from `sink`.
pub fn emit_startup_frame<Enc, Sink>(
    writability: Writability,
    timestamp: Duration,
    encoder: &mut Enc,
    sink: &mut Sink,
) -> Result<StartupFrameOutcome<Enc::Error>, Sink::Error>
where
    Enc: StartupFrameEncoder,
    Sink: StartupFrameSink,
{
    if writability == Writability::Stopped {
        return Ok(StartupFrameOutcome::Skipped);
    }
    let outputs = match encoder.encode_startup_frame(timestamp) {
        Ok(outputs) => outputs,
        Err(error) => return Ok(StartupFrameOutcome::FailedToEncode(error)),
    };
    let mut current_writability = writability;
    let mut sent_packets = 0usize;
    let mut pending = Vec::new();
    for output in outputs {
        match current_writability {
            Writability::Writable => match sink.send(output.command)? {
                Sent::Writability(next) => {
                    current_writability = next;
                    sent_packets = sent_packets.saturating_add(1);
                }
                Sent::SessionEnded => return Ok(StartupFrameOutcome::SessionEnded),
            },
            Writability::CreditExhausted => pending.push(output),
            Writability::Stopped => {}
        }
    }
    Ok(StartupFrameOutcome::Emitted {
        sent_packets,
        writability: current_writability,
        pending,
    })
}
