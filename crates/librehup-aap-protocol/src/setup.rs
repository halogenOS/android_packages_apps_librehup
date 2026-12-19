// SPDX-License-Identifier: GPL-3.0-only
use prost::Message as _;

use crate::security::Security;
use crate::{Assembler, Decoder, Frame, Identity, Link, Message, SetupError};

const CONTROL_CHANNEL: u8 = 0;
const VERSION_REQUEST: u16 = 1;
const VERSION_RESPONSE: u16 = 2;
const TLS_HANDSHAKE: u16 = 3;
const AUTHENTICATION_COMPLETE: u16 = 4;
const SUPPORTED_MAJOR: u16 = 1;
const MAXIMUM_MINOR: u16 = 7;
const STATUS_SUCCESS: u16 = 0;
const STATUS_FAILURE: u16 = u16::MAX;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SetupEvent {
    VersionNegotiated { major: u16, minor: u16 },
    ReadyForDiscovery,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Phase {
    Version,
    Handshake,
    Authentication,
    Ready,
    Failed,
}

impl Phase {
    const fn expected_message(self) -> Option<u16> {
        match self {
            Self::Version => Some(VERSION_REQUEST),
            Self::Handshake => Some(TLS_HANDSHAKE),
            Self::Authentication => Some(AUTHENTICATION_COMPLETE),
            Self::Ready | Self::Failed => None,
        }
    }
}

#[derive(prost::Message)]
struct AuthenticationStatus {
    #[prost(int32, optional, tag = "1")]
    status: Option<i32>,
}

pub struct Setup {
    decoder: Decoder,
    assembler: Assembler,
    security: Security,
    phase: Phase,
    output: Vec<u8>,
}

pub struct AuthenticatedSetup {
    decoder: Decoder,
    assembler: Assembler,
    security: Security,
    output: Vec<u8>,
}

impl AuthenticatedSetup {
    #[must_use]
    pub fn into_link(self) -> Link {
        Link::new(self.decoder, self.assembler, self.security, self.output)
    }
}

impl Setup {
    /// # Errors
    /// Returns an error when the TLS server session cannot be initialized.
    pub fn new(identity: &Identity) -> Result<Self, SetupError> {
        Ok(Self {
            decoder: Decoder::default(),
            assembler: Assembler::default(),
            security: Security::new(identity)?,
            phase: Phase::Version,
            output: Vec::new(),
        })
    }

    /// # Errors
    /// Rejects invalid negotiation, handshake order, authentication, and service traffic. Any
    /// error makes the setup terminal.
    pub fn receive(&mut self, bytes: &[u8]) -> Result<Vec<SetupEvent>, SetupError> {
        if self.phase == Phase::Failed {
            return Err(SetupError::SetupFailed);
        }
        match self.receive_frames(bytes) {
            Ok(events) => Ok(events),
            Err(error) => {
                self.phase = Phase::Failed;
                Err(error)
            }
        }
    }

    #[must_use]
    pub fn take_output(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.output)
    }

    /// # Errors
    /// Returns the original setup if authentication has not completed.
    pub fn into_authenticated(self) -> Result<AuthenticatedSetup, Box<Self>> {
        if self.phase != Phase::Ready {
            return Err(Box::new(self));
        }
        Ok(AuthenticatedSetup {
            decoder: self.decoder,
            assembler: self.assembler,
            security: self.security,
            output: self.output,
        })
    }

    fn receive_frames(&mut self, bytes: &[u8]) -> Result<Vec<SetupEvent>, SetupError> {
        self.decoder.push(bytes);
        let mut events = Vec::new();
        while let Some(frame) = self.decoder.next_frame()? {
            if let Some(event) = self.receive_frame(frame)? {
                events.push(event);
                if self.phase == Phase::Ready {
                    break;
                }
            }
        }
        Ok(events)
    }

    fn receive_frame(&mut self, mut frame: Frame) -> Result<Option<SetupEvent>, SetupError> {
        if frame.channel() != CONTROL_CHANNEL {
            return Err(self.service_traffic_error(frame.channel(), frame.is_encrypted()));
        }
        let mut decrypted = false;
        if frame.is_encrypted() {
            match self.phase {
                Phase::Authentication => {
                    frame.payload = self.security.receive(frame.payload())?;
                    decrypted = true;
                }
                Phase::Ready => return Err(SetupError::SetupAlreadyComplete),
                Phase::Version | Phase::Handshake | Phase::Failed => {
                    return Err(SetupError::EncryptedTrafficBeforeTls);
                }
            }
        }
        let Some(message) = (if decrypted {
            self.assembler.push_decrypted(frame)
        } else {
            self.assembler.push(frame)
        })?
        else {
            return Ok(None);
        };
        self.receive_message(&message)
    }

    fn service_traffic_error(&self, channel: u8, encrypted: bool) -> SetupError {
        match (self.phase, encrypted) {
            (Phase::Ready, _) => SetupError::SetupAlreadyComplete,
            (_, false) => SetupError::PlaintextServiceTraffic { channel },
            (Phase::Authentication, true) => {
                SetupError::ServiceTrafficBeforeAuthentication { channel }
            }
            (Phase::Version | Phase::Handshake | Phase::Failed, true) => {
                SetupError::EncryptedTrafficBeforeTls
            }
        }
    }

    fn receive_message(&mut self, message: &Message) -> Result<Option<SetupEvent>, SetupError> {
        match (self.phase, message.id()) {
            (Phase::Version, VERSION_REQUEST) => self.negotiate_version(message.body()),
            (Phase::Handshake, TLS_HANDSHAKE) => self.read_handshake(message.body()),
            (Phase::Authentication, AUTHENTICATION_COMPLETE) => self.authenticate(message.body()),
            (Phase::Version | Phase::Handshake, AUTHENTICATION_COMPLETE) => {
                Err(SetupError::AuthenticationBeforeTls)
            }
            (Phase::Ready, _) => Err(SetupError::SetupAlreadyComplete),
            (phase, received) => Err(SetupError::UnexpectedMessage {
                expected: phase.expected_message().unwrap_or(received),
                received,
            }),
        }
    }

    fn negotiate_version(&mut self, body: &[u8]) -> Result<Option<SetupEvent>, SetupError> {
        if body.len() != 4 {
            return Err(SetupError::InvalidVersionRequestLength { actual: body.len() });
        }
        let major = u16::from_be_bytes([body[0], body[1]]);
        let minor = u16::from_be_bytes([body[2], body[3]]);
        let compatible = major == SUPPORTED_MAJOR && minor <= MAXIMUM_MINOR;
        let response = [
            SUPPORTED_MAJOR,
            minor.min(MAXIMUM_MINOR),
            if compatible {
                STATUS_SUCCESS
            } else {
                STATUS_FAILURE
            },
        ];
        let body = response
            .into_iter()
            .flat_map(u16::to_be_bytes)
            .collect::<Vec<_>>();
        self.queue_message(VERSION_RESPONSE, body)?;
        if major != SUPPORTED_MAJOR {
            return Err(SetupError::UnsupportedMajorVersion { received: major });
        }
        if minor > MAXIMUM_MINOR {
            return Err(SetupError::UnsupportedMinorVersion { received: minor });
        }
        self.phase = Phase::Handshake;
        Ok(Some(SetupEvent::VersionNegotiated { major, minor }))
    }

    fn read_handshake(&mut self, body: &[u8]) -> Result<Option<SetupEvent>, SetupError> {
        if body.is_empty() {
            return Err(SetupError::EmptyTlsHandshake);
        }
        self.security.read(body)?;
        if !self.security.read_plaintext()?.is_empty() {
            return Err(SetupError::ApplicationDataDuringHandshake);
        }
        let outgoing = self.security.drain()?;
        if !outgoing.is_empty() {
            self.queue_message(TLS_HANDSHAKE, outgoing)?;
        }
        if !self.security.is_handshaking() {
            self.phase = Phase::Authentication;
        }
        Ok(None)
    }

    fn authenticate(&mut self, body: &[u8]) -> Result<Option<SetupEvent>, SetupError> {
        let status = AuthenticationStatus::decode(body)
            .map_err(SetupError::DecodeAuthenticationStatus)?
            .status
            .ok_or(SetupError::MissingAuthenticationStatus)?;
        if status != 0 {
            return Err(SetupError::AuthenticationRejected { status });
        }
        self.phase = Phase::Ready;
        Ok(Some(SetupEvent::ReadyForDiscovery))
    }

    fn queue_message(&mut self, id: u16, body: Vec<u8>) -> Result<(), SetupError> {
        let message = Message::new(CONTROL_CHANNEL, id, false, false, body);
        self.output.extend_from_slice(&message.encode()?);
        Ok(())
    }
}
