// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::mem;
use std::num::{NonZeroU32, TryFromIntError};
use std::time::Duration;

use librehup_aap_protocol::Outbox;
use prost::Message as _;

use crate::wire::{
    ACK, Ack, Config, MEDIA_CONFIGURATION, MEDIA_DATA, SETUP, START, STOP, Setup, Start,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Writability {
    Stopped,
    CreditExhausted,
    Writable,
}

#[derive(Debug)]
pub enum MediaError {
    UnexpectedOpen,
    UnexpectedConfiguration,
    DecodeConfiguration(prost::DecodeError),
    ConfigurationRejected { status: i32 },
    MissingCreditWindow,
    ZeroCreditWindow,
    NoAcceptedConfiguration,
    StartOutsideAcceptedConfigurations,
    DecodeAcknowledgement(prost::DecodeError),
    MissingAcknowledgementCount,
    AcknowledgementSession { received: i32, expected: i32 },
    AcknowledgementExceedsOutstanding { count: u32, outstanding: u32 },
    TimestampNotRepresentable(TryFromIntError),
    OutstandingPacketsExhausted,
    SessionsExhausted,
}

impl Display for MediaError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnexpectedOpen => formatter.write_str("media channel opened twice"),
            Self::UnexpectedConfiguration => {
                formatter.write_str("media configuration arrived outside configuration")
            }
            Self::DecodeConfiguration(_) => {
                formatter.write_str("cannot decode media configuration")
            }
            Self::ConfigurationRejected { status } => {
                write!(
                    formatter,
                    "receiver rejected media configuration with status {status}"
                )
            }
            Self::MissingCreditWindow => formatter.write_str("media credit window is missing"),
            Self::ZeroCreditWindow => formatter.write_str("media credit window is zero"),
            Self::NoAcceptedConfiguration => {
                formatter.write_str("the service cannot use any accepted media configuration")
            }
            Self::StartOutsideAcceptedConfigurations => formatter
                .write_str("the media start names a format that the receiver did not accept"),
            Self::DecodeAcknowledgement(_) => {
                formatter.write_str("cannot decode media acknowledgement")
            }
            Self::MissingAcknowledgementCount => {
                formatter.write_str("media acknowledgement count is missing")
            }
            Self::AcknowledgementSession { received, expected } => write!(
                formatter,
                "media acknowledgement session {received} does not match {expected}"
            ),
            Self::AcknowledgementExceedsOutstanding { count, outstanding } => write!(
                formatter,
                "media acknowledgement count {count} exceeds {outstanding} outstanding packets"
            ),
            Self::TimestampNotRepresentable(_) => {
                formatter.write_str("media timestamp exceeds the microsecond wire field")
            }
            Self::OutstandingPacketsExhausted => {
                formatter.write_str("outstanding media packet count is exhausted")
            }
            Self::SessionsExhausted => formatter.write_str("media sessions are exhausted"),
        }
    }
}

impl StdError for MediaError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::DecodeConfiguration(error) | Self::DecodeAcknowledgement(error) => Some(error),
            Self::TimestampNotRepresentable(error) => Some(error),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Stage {
    Opening,
    Configuring,
    Ready,
    Started,
    Disabled,
}

pub(crate) enum Configuration {
    Wait,
    Accept {
        window: NonZeroU32,
        indices: Vec<u32>,
    },
}

pub(crate) struct Stream {
    stage: Stage,
    first_session: i32,
    session: i32,
    configuration: u32,
    window: u32,
    outstanding: u32,
}

impl Stream {
    pub(crate) const fn new(session: i32) -> Self {
        Self {
            stage: Stage::Opening,
            first_session: session,
            session,
            configuration: 0,
            window: 0,
            outstanding: 0,
        }
    }

    pub(crate) const fn stage(&self) -> Stage {
        self.stage
    }

    pub(crate) const fn configuration(&self) -> u32 {
        self.configuration
    }

    pub(crate) fn disable(&mut self) {
        self.stage = Stage::Disabled;
    }

    pub(crate) fn opened<E>(&mut self, codec: i32, out: &mut Outbox<E>) -> Result<(), MediaError> {
        if self.stage != Stage::Opening {
            return Err(MediaError::UnexpectedOpen);
        }
        self.stage = Stage::Configuring;
        out.send(SETUP, Setup { codec }.encode_to_vec());
        Ok(())
    }

    pub(crate) fn configuration_from(&self, body: &[u8]) -> Result<Configuration, MediaError> {
        if self.stage != Stage::Configuring {
            return Err(MediaError::UnexpectedConfiguration);
        }
        let config = Config::decode(body).map_err(MediaError::DecodeConfiguration)?;
        match config.status {
            1 => Ok(Configuration::Wait),
            2 => {
                let window = config.max_unacked.ok_or(MediaError::MissingCreditWindow)?;
                let window = NonZeroU32::new(window).ok_or(MediaError::ZeroCreditWindow)?;
                if config.configurations.is_empty() {
                    return Err(MediaError::NoAcceptedConfiguration);
                }
                Ok(Configuration::Accept {
                    window,
                    indices: config.configurations,
                })
            }
            status => Err(MediaError::ConfigurationRejected { status }),
        }
    }

    pub(crate) const fn accept(&mut self, window: NonZeroU32, configuration: u32) {
        self.window = window.get();
        self.configuration = configuration;
        self.stage = Stage::Ready;
    }

    pub(crate) const fn start_with(&mut self, configuration: u32) {
        self.configuration = configuration;
    }

    pub(crate) fn start_if_ready<E>(&mut self, focus: bool, out: &mut Outbox<E>) -> bool {
        if self.stage != Stage::Ready || !focus {
            return false;
        }
        out.send(
            START,
            Start {
                session: self.session,
                configuration: self.configuration,
            }
            .encode_to_vec(),
        );
        self.stage = Stage::Started;
        true
    }

    pub(crate) fn stop<E>(&mut self, out: &mut Outbox<E>) -> Result<u32, MediaError> {
        if self.stage != Stage::Started {
            return Ok(0);
        }
        self.session = self
            .session
            .checked_add(1)
            .ok_or(MediaError::SessionsExhausted)?;
        out.send(STOP, Vec::new());
        self.stage = Stage::Ready;
        Ok(mem::take(&mut self.outstanding))
    }

    pub(crate) fn writability(&self, focus: bool) -> Writability {
        if self.stage != Stage::Started || !focus {
            Writability::Stopped
        } else if self.outstanding >= self.window {
            Writability::CreditExhausted
        } else {
            Writability::Writable
        }
    }

    pub(crate) fn send_media<E>(
        &mut self,
        focus: bool,
        timestamp: Option<Duration>,
        bytes: &[u8],
        out: &mut Outbox<E>,
    ) -> Result<bool, MediaError> {
        if self.writability(focus) != Writability::Writable {
            return Ok(false);
        }
        let (id, mut body) = match timestamp {
            Some(timestamp) => {
                let micros = u64::try_from(timestamp.as_micros())
                    .map_err(MediaError::TimestampNotRepresentable)?;
                let mut body = Vec::with_capacity(bytes.len().saturating_add(8));
                body.extend_from_slice(&micros.to_be_bytes());
                (MEDIA_DATA, body)
            }
            None => (MEDIA_CONFIGURATION, Vec::with_capacity(bytes.len())),
        };
        body.extend_from_slice(bytes);
        self.outstanding = self
            .outstanding
            .checked_add(1)
            .ok_or(MediaError::OutstandingPacketsExhausted)?;
        out.send(id, body);
        Ok(true)
    }

    pub(crate) fn acknowledge(&mut self, body: &[u8]) -> Result<u32, MediaError> {
        let ack = Ack::decode(body).map_err(MediaError::DecodeAcknowledgement)?;
        let count = ack.count.ok_or(MediaError::MissingAcknowledgementCount)?;
        if (self.first_session..self.session).contains(&ack.session) {
            return Ok(0);
        }
        if ack.session != self.session {
            return Err(MediaError::AcknowledgementSession {
                received: ack.session,
                expected: self.session,
            });
        }
        self.outstanding = self.outstanding.checked_sub(count).ok_or(
            MediaError::AcknowledgementExceedsOutstanding {
                count,
                outstanding: self.outstanding,
            },
        )?;
        Ok(count)
    }

    pub(crate) const fn is_ack(id: u16) -> bool {
        id == ACK
    }
}
