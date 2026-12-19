// SPDX-License-Identifier: GPL-3.0-only
use std::fmt::{Display, Formatter};

use prost::Message;

use crate::frame::{Decoder, Frame};
use crate::message::{
    CONNECT_STATUS, ConnectStatusMessage, FrequencyAnnouncement, INFORMATION_REQUEST,
    INFORMATION_RESPONSE, InformationResponse, PING_REQUEST, PING_RESPONSE, START_REQUEST,
    START_RESPONSE, StartRequest, StartResponse, UNKNOWN_SERIAL, VERSION_REQUEST, VERSION_RESPONSE,
    VersionRequest, VersionResponse,
};
use crate::{
    AccessPoint, BootstrapParameters, DecodeFailure, Error, Frequency, ProjectionEndpoint,
    StartRefusal, frame,
};

const SUPPORTED_MAJORS: [i32; 5] = [0, 1, 4, 5, 6];
const FIRST_WITHOUT_CONNECT_STATUS: (i32, i32) = (4, 5);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConnectStatus {
    Success,
    WifiIncorrectCredentials,
    WifiNetworkUnavailable,
    InvalidHost,
    CheckPhone,
}

impl ConnectStatus {
    const fn setup_status(self) -> SetupStatus {
        match self {
            Self::Success => SetupStatus::Success,
            Self::WifiIncorrectCredentials => SetupStatus::WifiIncorrectCredentials,
            Self::WifiNetworkUnavailable => SetupStatus::WifiNetworkUnavailable,
            Self::InvalidHost => SetupStatus::InvalidHost,
            Self::CheckPhone => SetupStatus::CheckPhone,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SetupStatus {
    Success,
    NoCompatibleVersion,
    WifiIncorrectCredentials,
    ProjectionAlreadyStarted,
    WifiDisabled,
    WifiNotStarted,
    InvalidHost,
    CheckPhone,
    WifiNetworkUnavailable,
    Unknown(i32),
}

impl SetupStatus {
    fn from_wire(wire: i32) -> Self {
        [
            Self::Success,
            Self::NoCompatibleVersion,
            Self::WifiIncorrectCredentials,
            Self::ProjectionAlreadyStarted,
            Self::WifiDisabled,
            Self::WifiNotStarted,
            Self::InvalidHost,
            Self::CheckPhone,
            Self::WifiNetworkUnavailable,
        ]
        .into_iter()
        .find(|status| status.wire() == wire)
        .unwrap_or(Self::Unknown(wire))
    }

    #[must_use]
    pub const fn wire(self) -> i32 {
        match self {
            Self::Success => 0,
            Self::NoCompatibleVersion => -1,
            Self::WifiIncorrectCredentials => -3,
            Self::ProjectionAlreadyStarted => -4,
            Self::WifiDisabled => -5,
            Self::WifiNotStarted => -6,
            Self::InvalidHost => -7,
            Self::CheckPhone => -9,
            Self::WifiNetworkUnavailable => -11,
            Self::Unknown(wire) => wire,
        }
    }
}

impl Display for SetupStatus {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Success => formatter.write_str("Success"),
            Self::Unknown(wire) => write!(formatter, "Unknown ({wire})"),
            other => write!(formatter, "{other:?} ({})", other.wire()),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ProtocolVersion {
    major: i32,
    minor: i32,
}

impl ProtocolVersion {
    fn is_supported(self) -> bool {
        SUPPORTED_MAJORS.contains(&self.major) && self.minor >= 0
    }

    fn expects_connect_status(self) -> bool {
        (self.major, self.minor) < FIRST_WITHOUT_CONNECT_STATUS
    }
}

impl Display for ProtocolVersion {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}.{}", self.major, self.minor)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BootstrapMessageDetails {
    Redacted,
    Length(usize),
    Version {
        length: usize,
        version: ProtocolVersion,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OutboundFrame {
    id: u16,
    payload_len: usize,
    handshake: bool,
    bytes: Vec<u8>,
}

impl OutboundFrame {
    #[must_use]
    pub const fn id(&self) -> u16 {
        self.id
    }

    #[must_use]
    pub const fn payload_len(&self) -> usize {
        self.payload_len
    }

    #[must_use]
    pub const fn is_handshake(&self) -> bool {
        self.handshake
    }

    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Phase {
    Receiver,
    Start,
    VehicleWifiStart,
    Information,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum LinkState {
    Active,
    Failed,
    Closed,
}

#[derive(Debug, Eq, PartialEq)]
pub enum Event {
    Received {
        id: u16,
        details: BootstrapMessageDetails,
    },
    StartResponse(SetupStatus),
    VehicleWifiStarting,
    VehicleWifiStarted,
    Parameters(BootstrapParameters),
    ControlMessageFailed(Error),
    LinkClosed,
}

pub struct Bootstrap {
    decoder: Decoder,
    phase: Phase,
    version: Option<ProtocolVersion>,
    announced_frequency: Option<Frequency>,
    endpoint: Option<ProjectionEndpoint>,
    access_point: Option<AccessPoint>,
    parameters_reported: bool,
    connect_status_sent: bool,
    link: LinkState,
    output: Vec<OutboundFrame>,
}

impl Bootstrap {
    #[must_use]
    pub fn new() -> Self {
        Self {
            decoder: Decoder::default(),
            phase: Phase::Receiver,
            version: None,
            announced_frequency: None,
            endpoint: None,
            access_point: None,
            parameters_reported: false,
            connect_status_sent: false,
            link: LinkState::Active,
            output: Vec::new(),
        }
    }

    /// # Errors
    /// Returns an error if the link is no longer active.
    pub fn push(&mut self, bytes: &[u8]) -> Result<(), Error> {
        self.ensure_active()?;
        self.decoder.push(bytes);
        Ok(())
    }

    /// # Errors
    /// Returns a terminal setup error before parameters are reported. Later message
    /// failures are recoverable events.
    pub fn next_events(&mut self) -> Result<Option<Vec<Event>>, Error> {
        self.ensure_active()?;
        let Some(frame) = self.decoder.next_frame() else {
            return Ok(None);
        };
        let result = self.process_frame(&frame);
        if result.is_err() {
            self.link = LinkState::Failed;
        }
        result.map(Some)
    }

    /// # Errors
    /// Returns an error if the link closed or encoding failed.
    pub fn report_connect_status(&mut self, status: ConnectStatus) -> Result<(), Error> {
        if self.link == LinkState::Closed {
            return Err(Error::LinkClosed);
        }
        if self.endpoint.is_none()
            || self.connect_status_sent
            || self
                .version
                .is_some_and(|version| !version.expects_connect_status())
        {
            return Ok(());
        }
        self.connect_status_sent = true;
        let message = ConnectStatusMessage {
            status: status.setup_status().wire(),
        };
        let result = self.queue_frame(CONNECT_STATUS, &message.encode_to_vec(), false);
        if result.is_err() {
            self.link = LinkState::Failed;
        }
        result
    }

    /// # Errors
    /// Returns an error for a truncated frame or a close before parameters were reported.
    pub fn close(&mut self) -> Result<Vec<Event>, Error> {
        self.ensure_active()?;
        self.link = LinkState::Closed;
        if let Err(error) = self.decoder.finish() {
            self.link = LinkState::Failed;
            return Err(error);
        }
        if self.parameters_reported {
            Ok(vec![Event::LinkClosed])
        } else {
            self.link = LinkState::Failed;
            if self.phase == Phase::VehicleWifiStart {
                Err(Error::ClosedBeforeVehicleWifiStarted)
            } else {
                Err(Error::PeerClosed)
            }
        }
    }

    #[must_use]
    pub fn take_frames(&mut self) -> Vec<OutboundFrame> {
        std::mem::take(&mut self.output)
    }

    fn ensure_active(&self) -> Result<(), Error> {
        match self.link {
            LinkState::Active => Ok(()),
            LinkState::Failed => Err(Error::HandshakeFailed),
            LinkState::Closed => Err(Error::LinkClosed),
        }
    }

    fn process_frame(&mut self, frame: &Frame) -> Result<Vec<Event>, Error> {
        let report_received = !self.parameters_reported;
        let outcome = match frame.id {
            VERSION_REQUEST => self.receive_version(&frame.payload).map(|version| {
                (
                    Event::Received {
                        id: VERSION_REQUEST,
                        details: BootstrapMessageDetails::Version {
                            length: frame.payload.len(),
                            version,
                        },
                    },
                    None,
                )
            }),
            START_REQUEST => self.receive_start_request(&frame.payload).map(|event| {
                (
                    Event::Received {
                        id: START_REQUEST,
                        details: BootstrapMessageDetails::Length(frame.payload.len()),
                    },
                    event,
                )
            }),
            START_RESPONSE => self
                .receive_start_response(&frame.payload)
                .map(|(status, event)| (Event::StartResponse(status), event)),
            INFORMATION_RESPONSE => self.receive_information(&frame.payload).map(|()| {
                (
                    Event::Received {
                        id: INFORMATION_RESPONSE,
                        details: BootstrapMessageDetails::Redacted,
                    },
                    None,
                )
            }),
            PING_REQUEST => self.queue(PING_RESPONSE, &frame.payload).map(|()| {
                (
                    Event::Received {
                        id: PING_REQUEST,
                        details: BootstrapMessageDetails::Length(frame.payload.len()),
                    },
                    None,
                )
            }),
            id => Ok((
                Event::Received {
                    id,
                    details: BootstrapMessageDetails::Length(frame.payload.len()),
                },
                None,
            )),
        };

        let mut events = Vec::new();
        match outcome {
            Ok((received, follow_up)) => {
                if report_received {
                    events.push(received);
                }
                events.extend(follow_up);
                if let Some(parameters) = self.parameters() {
                    events.push(Event::Parameters(parameters));
                }
            }
            Err(error) if self.parameters_reported => {
                events.push(Event::ControlMessageFailed(error));
            }
            Err(error) => return Err(error),
        }
        Ok(events)
    }

    fn receive_version(&mut self, payload: &[u8]) -> Result<ProtocolVersion, Error> {
        let request: VersionRequest = decode(VERSION_REQUEST, payload)?;
        let malformed = || Error::MalformedMessage {
            id: VERSION_REQUEST,
        };
        let version = ProtocolVersion {
            major: request.major.ok_or_else(malformed)?,
            minor: request.minor.ok_or_else(malformed)?,
        };
        let announced_frequency = FrequencyAnnouncement::decode(payload)
            .ok()
            .and_then(|announcement| announcement.megahertz)
            .map(Frequency::new);
        let status = if version.is_supported() {
            SetupStatus::Success
        } else {
            SetupStatus::NoCompatibleVersion
        };
        let response = VersionResponse {
            major: version.major,
            minor: version.minor,
            serial: UNKNOWN_SERIAL.to_owned(),
            status: status.wire(),
        };
        self.queue(VERSION_RESPONSE, &response.encode_to_vec())?;
        if !version.is_supported() {
            return Err(Error::UnsupportedVersion {
                major: version.major,
                minor: version.minor,
            });
        }
        self.version = Some(version);
        self.announced_frequency = announced_frequency;
        if matches!(self.phase, Phase::Receiver | Phase::Start) && self.endpoint.is_none() {
            self.queue(START_REQUEST, &[])?;
            self.phase = Phase::Start;
        }
        Ok(version)
    }

    fn receive_start_request(&mut self, payload: &[u8]) -> Result<Option<Event>, Error> {
        let request: StartRequest = decode(START_REQUEST, payload)?;
        self.endpoint = Some(
            ProjectionEndpoint::new(request.address, request.port)
                .ok_or(Error::MalformedMessage { id: START_REQUEST })?,
        );
        let started = self.vehicle_wifi_started();
        if self.phase != Phase::Information {
            self.request_information()?;
        }
        let response = StartResponse {
            address: None,
            port: None,
            status: Some(SetupStatus::Success.wire()),
        };
        self.queue(START_RESPONSE, &response.encode_to_vec())?;
        Ok(started)
    }

    fn receive_start_response(
        &mut self,
        payload: &[u8],
    ) -> Result<(SetupStatus, Option<Event>), Error> {
        let response: StartResponse = decode(START_RESPONSE, payload)?;
        let status = SetupStatus::from_wire(response.status.unwrap_or(SetupStatus::Success.wire()));
        if self.endpoint.is_some() {
            return Ok((status, None));
        }
        match status {
            SetupStatus::Success => {
                let address = response
                    .address
                    .ok_or(Error::MalformedMessage { id: START_RESPONSE })?;
                let port = response
                    .port
                    .ok_or(Error::MalformedMessage { id: START_RESPONSE })?;
                self.endpoint = Some(
                    ProjectionEndpoint::new(address, port)
                        .ok_or(Error::MalformedMessage { id: START_RESPONSE })?,
                );
                let started = self.vehicle_wifi_started();
                self.request_information()?;
                Ok((status, started))
            }
            SetupStatus::WifiNotStarted => {
                self.phase = Phase::VehicleWifiStart;
                Ok((status, Some(Event::VehicleWifiStarting)))
            }
            SetupStatus::WifiDisabled => Err(Error::StartRefused {
                status: StartRefusal::VehicleWifiDisabled,
            }),
            SetupStatus::WifiNetworkUnavailable => Err(Error::StartRefused {
                status: StartRefusal::VehicleWifiNetworkUnavailable,
            }),
            SetupStatus::ProjectionAlreadyStarted => Err(Error::StartRefused {
                status: StartRefusal::ProjectionAlreadyStarted,
            }),
            SetupStatus::Unknown(wire) => Err(Error::StartRefused {
                status: StartRefusal::Unknown(wire),
            }),
            SetupStatus::NoCompatibleVersion => Err(Error::UnsupportedSetup),
            SetupStatus::InvalidHost => Err(Error::StartRefused {
                status: StartRefusal::InvalidHost,
            }),
            SetupStatus::WifiIncorrectCredentials => Err(Error::StartRefused {
                status: StartRefusal::WifiIncorrectCredentials,
            }),
            SetupStatus::CheckPhone => Err(Error::CheckPhone),
        }
    }

    fn receive_information(&mut self, payload: &[u8]) -> Result<(), Error> {
        let response: InformationResponse = decode(INFORMATION_RESPONSE, payload)?;
        self.access_point = Some(response.into_access_point()?);
        Ok(())
    }

    fn vehicle_wifi_started(&self) -> Option<Event> {
        (self.phase == Phase::VehicleWifiStart).then_some(Event::VehicleWifiStarted)
    }

    fn request_information(&mut self) -> Result<(), Error> {
        if self.access_point.is_none() {
            self.queue(INFORMATION_REQUEST, &[])?;
        }
        self.phase = Phase::Information;
        Ok(())
    }

    fn parameters(&mut self) -> Option<BootstrapParameters> {
        if self.parameters_reported {
            return None;
        }
        let parameters = BootstrapParameters::new(
            self.access_point.clone()?,
            self.endpoint.clone()?,
            self.announced_frequency,
        );
        self.parameters_reported = true;
        Some(parameters)
    }

    fn queue(&mut self, id: u16, payload: &[u8]) -> Result<(), Error> {
        self.queue_frame(id, payload, !self.parameters_reported)
    }

    fn queue_frame(&mut self, id: u16, payload: &[u8], handshake: bool) -> Result<(), Error> {
        let mut bytes = Vec::with_capacity(frame::HEADER_LENGTH + payload.len());
        frame::encode(id, payload, &mut bytes)?;
        self.output.push(OutboundFrame {
            id,
            payload_len: payload.len(),
            handshake,
            bytes,
        });
        Ok(())
    }
}

impl Default for Bootstrap {
    fn default() -> Self {
        Self::new()
    }
}

fn decode<M: Message + Default>(id: u16, payload: &[u8]) -> Result<M, Error> {
    M::decode(payload).map_err(|cause| Error::MessageDecodeFailed {
        id,
        cause: DecodeFailure::new(cause),
    })
}
