// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::time::Duration;

use librehup_hosted_audio::{Converter, HostedAudio, StreamRing, VehicleAudioChannel};

use crate::memory::OutputMemory;
use crate::outputs::{DeviceOutputs, PlayRefusal, RegisteredStream, StreamId};
use crate::ring::DirectRing;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) struct Registration {
    number: i64,
    channel: VehicleAudioChannel,
}

impl Registration {
    pub(crate) const fn new(number: i64, channel: VehicleAudioChannel) -> Self {
        Self { number, channel }
    }

    pub(crate) const fn number(self) -> i64 {
        self.number
    }

    pub(crate) const fn channel(self) -> VehicleAudioChannel {
        self.channel
    }
}

pub struct DirectOutputEvent<M, E>(Change<M, E>);

enum Change<M, E> {
    Opened {
        stream: RegisteredStream,
        ring: Result<DirectRing<M>, E>,
    },
    Closed(RegisteredStream),
    Ended {
        registration: Registration,
        ended_below: i64,
    },
}

impl<M: OutputMemory + 'static, E> DirectOutputEvent<M, E> {
    pub(crate) const fn opened(
        registration: Registration,
        stream: StreamId,
        ring: Result<DirectRing<M>, E>,
    ) -> Self {
        Self(Change::Opened {
            stream: RegisteredStream {
                registration,
                stream,
            },
            ring,
        })
    }

    pub(crate) const fn closed(registration: Registration, stream: StreamId) -> Self {
        Self(Change::Closed(RegisteredStream {
            registration,
            stream,
        }))
    }

    pub(crate) const fn ended(registration: Registration, ended_below: i64) -> Self {
        Self(Change::Ended {
            registration,
            ended_below,
        })
    }

    #[must_use]
    pub const fn channel(&self) -> VehicleAudioChannel {
        self.registration().channel()
    }

    /// # Errors
    /// Returns an error for a ring that cannot be read and for a ring that librehup does not
    /// play, whose frames it consumes unplayed.
    pub fn record<R: StreamRing, C: Converter>(
        self,
        outputs: &mut DeviceOutputs<M>,
        audio: &mut HostedAudio<R, C>,
        now: Duration,
    ) -> Result<(), PlayError<E, C::Error>> {
        if outputs.has_ended(self.registration()) {
            return Ok(());
        }
        match self.0 {
            Change::Opened {
                stream,
                ring: Ok(ring),
            } => outputs
                .play(stream, ring, audio, now)
                .map_err(|refusal| PlayError::Refused {
                    stream: stream.stream,
                    refusal,
                }),
            Change::Opened {
                stream,
                ring: Err(error),
            } => {
                outputs.end(stream, audio, now);
                Err(PlayError::Open {
                    stream: stream.stream,
                    error,
                })
            }
            Change::Closed(stream) => {
                outputs.end(stream, audio, now);
                Ok(())
            }
            Change::Ended {
                registration,
                ended_below,
            } => {
                outputs.end_registration(registration, ended_below, audio, now);
                Ok(())
            }
        }
    }

    const fn registration(&self) -> Registration {
        match &self.0 {
            Change::Opened { stream, .. } | Change::Closed(stream) => stream.registration,
            Change::Ended { registration, .. } => *registration,
        }
    }
}

#[derive(Debug)]
pub enum PlayError<E, H> {
    Open {
        stream: StreamId,
        error: E,
    },
    Refused {
        stream: StreamId,
        refusal: PlayRefusal<H>,
    },
}

impl<E, H> Display for PlayError<E, H> {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Open { stream, .. } => {
                write!(
                    formatter,
                    "cannot open the direct output stream {stream} of a device app"
                )
            }
            Self::Refused { stream, .. } => write!(
                formatter,
                "librehup does not play the direct output stream {stream} of a device app"
            ),
        }
    }
}

impl<E: StdError + 'static, H: StdError + 'static> StdError for PlayError<E, H> {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Open { error, .. } => Some(error),
            Self::Refused { refusal, .. } => Some(refusal),
        }
    }
}
