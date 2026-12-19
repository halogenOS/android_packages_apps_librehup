// SPDX-License-Identifier: GPL-3.0-only
mod wire;

use std::fmt::{Display, Formatter};
use std::io::{Read, Write};
use std::num::TryFromIntError;
use std::sync::Arc;
use std::time::Duration;

use librehup_aap_media::{AudioCommand, AudioFormat, AudioSinkKind, VideoOffer};
use librehup_aap_protocol::{Assembler, Decoder, Identity, SetupError};
use librehup_aap_session::{Config, ConfigError, Session};
use librehup_aap_vehicle_services::{VehicleServiceError, vehicle_services};
use librehup_projection_api::{
    ConnectionState, EventError, OpenError, ProjectionSession, Session as ProjectionSessionInfo,
    SessionId, Transport, TransportId, TransportKind,
};
use librehup_vehicle_data::vehicle_data_flow;
use rustls::pki_types::{CertificateDer, InvalidDnsNameError, ServerName};
use rustls::{ClientConfig, ClientConnection, RootCertStore};

pub const AUDIO_CHANNEL_FORMAT: AudioFormat = AudioFormat {
    sample_rate: 48_000,
    bit_depth: 16,
    channels: 2,
};

pub use wire::*;

pub const NOW: Duration = Duration::from_millis(100);

pub type Failure = librehup_aap_session::Failure<VehicleServiceError>;
pub type SessionError = librehup_aap_session::Error<VehicleServiceError>;
pub type CommandError = librehup_aap_session::CommandError<VehicleServiceError>;

#[derive(Debug)]
pub enum TestError {
    Failure(Failure),
    Config(ConfigError),
    Setup(SetupError),
    Tls(rustls::Error),
    Io(std::io::Error),
    Dns(InvalidDnsNameError),
    Length(TryFromIntError),
    ExpectedFailure,
    HandshakeStalled,
}

impl Display for TestError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Failure(_) => "the session under test failed",
            Self::Config(_) => "the session configuration of the test is invalid",
            Self::Setup(_) => "cannot set up the identity of the test",
            Self::Tls(_) => "the TLS peer of the test failed",
            Self::Io(_) => "an I/O call of the test failed",
            Self::Dns(_) => "the server name of the test is invalid",
            Self::Length(_) => "a length of the test does not fit its field",
            Self::ExpectedFailure => "expected a different test outcome",
            Self::HandshakeStalled => "TLS handshake did not finish",
        })
    }
}

impl std::error::Error for TestError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Failure(error) => Some(error),
            Self::Config(error) => Some(error),
            Self::Setup(error) => Some(error),
            Self::Tls(error) => Some(error),
            Self::Io(error) => Some(error),
            Self::Dns(error) => Some(error),
            Self::Length(error) => Some(error),
            Self::ExpectedFailure | Self::HandshakeStalled => None,
        }
    }
}

impl From<Failure> for TestError {
    fn from(error: Failure) -> Self {
        Self::Failure(error)
    }
}

impl From<ConfigError> for TestError {
    fn from(error: ConfigError) -> Self {
        Self::Config(error)
    }
}

impl From<SetupError> for TestError {
    fn from(error: SetupError) -> Self {
        Self::Setup(error)
    }
}

impl From<rustls::Error> for TestError {
    fn from(error: rustls::Error) -> Self {
        Self::Tls(error)
    }
}

impl From<std::io::Error> for TestError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<InvalidDnsNameError> for TestError {
    fn from(error: InvalidDnsNameError) -> Self {
        Self::Dns(error)
    }
}

impl From<TryFromIntError> for TestError {
    fn from(error: TryFromIntError) -> Self {
        Self::Length(error)
    }
}

impl From<librehup_aap_protocol::Error> for TestError {
    fn from(_error: librehup_aap_protocol::Error) -> Self {
        Self::ExpectedFailure
    }
}

pub type TestResult<T = ()> = Result<T, TestError>;

pub struct TestProjection {
    state: ConnectionState<Failure>,
}

impl TestProjection {
    fn new(kind: TransportKind) -> Self {
        let id = match kind {
            TransportKind::Usb => "usb-test",
            TransportKind::Wireless => "wireless-test",
            TransportKind::Forwarded => "forwarded-test",
        };
        Self {
            state: ConnectionState::Connecting {
                session: ProjectionSessionInfo::new(
                    SessionId::new(7),
                    Transport::new(TransportId::new(id), kind),
                ),
            },
        }
    }

    fn session(&self) -> TestResult<&ProjectionSessionInfo> {
        self.state.session().ok_or(TestError::ExpectedFailure)
    }

    fn check(&self, received: SessionId) -> Result<ProjectionSessionInfo, EventError> {
        let session = self.state.session().ok_or(EventError::UnexpectedSession {
            current: None,
            received,
        })?;
        if session.id() != received {
            return Err(EventError::UnexpectedSession {
                current: Some(session.id()),
                received,
            });
        }
        Ok(session.clone())
    }
}

impl ProjectionSession for TestProjection {
    type Failure = Failure;

    fn open(&mut self, _transport: Transport) -> Result<SessionId, OpenError> {
        Err(OpenError::SessionActive(
            self.session()
                .map_or(SessionId::new(7), ProjectionSessionInfo::id),
        ))
    }

    fn consent_granted(&mut self, session: SessionId) -> Result<(), EventError> {
        let session = self.check(session)?;
        self.state = ConnectionState::Connecting { session };
        Ok(())
    }

    fn projecting(&mut self, session: SessionId) -> Result<(), EventError> {
        let session = self.check(session)?;
        self.state = ConnectionState::Projecting { session };
        Ok(())
    }

    fn fail(&mut self, session: SessionId, failure: Failure) -> Result<(), EventError> {
        let session = self.check(session)?;
        self.state = ConnectionState::Failed { session, failure };
        Ok(())
    }

    fn stop(&mut self, session: SessionId) -> Result<(), EventError> {
        drop(self.check(session)?);
        self.state = ConnectionState::Idle;
        Ok(())
    }

    fn state(&self) -> &ConnectionState<Failure> {
        &self.state
    }
}

pub struct Harness {
    pub session: Session<TestProjection, VehicleServiceError>,
    peer: ClientConnection,
}

impl Harness {
    pub fn authenticated(kind: TransportKind) -> TestResult<Self> {
        Self::authenticated_with_encodable(kind, VideoOffer::every().collect())
    }

    pub fn authenticated_with_encodable(
        kind: TransportKind,
        encodable_video: Vec<VideoOffer>,
    ) -> TestResult<Self> {
        let config = Config::new(
            "test-phone",
            "test-installation",
            encodable_video,
            vehicle_services(vehicle_data_flow().0),
        )?;
        Self::authenticated_with_config(kind, config)
    }

    pub fn authenticated_with_config(
        kind: TransportKind,
        config: Config<VehicleServiceError>,
    ) -> TestResult<Self> {
        let generated = Identity::generate()?;
        let projection = TestProjection::new(kind);
        let mut session = Session::new(
            generated.identity(),
            config,
            projection,
            SessionId::new(7),
            || 0,
        )?;
        let mut peer = ClientConnection::new(
            client_config(generated.certificate().clone())?,
            server_name()?,
        )?;

        session.receive(&version_request()?, NOW)?;
        let _version_response = session.take_output();
        drive_tls(&mut session, &mut peer)?;
        let authentication = encrypted_message(&mut peer, 0, 4, &[8, 0], false)?;
        session.receive(&authentication, NOW)?;
        let mut harness = Self { session, peer };
        let discovery = harness.sent()?;
        assert_eq!(discovery.len(), 1);
        assert_eq!(discovery[0].channel, 0);
        assert_eq!(discovery[0].id, 5);
        Ok(harness)
    }

    pub fn discover(&mut self, channels: &[Vec<u8>]) -> TestResult {
        let body = discovery_response(channels);
        self.receive(0, 6, &body, false)
    }

    pub fn receive(&mut self, channel: u8, id: u16, body: &[u8], control: bool) -> TestResult {
        let message = encrypted_message(&mut self.peer, channel, id, body, control)?;
        self.session.receive(&message, NOW)?;
        Ok(())
    }

    pub fn receive_coalesced(&mut self, messages: &[(u8, u16, &[u8], bool)]) -> TestResult {
        let mut bytes = Vec::new();
        for &(channel, id, body, control) in messages {
            bytes.extend(encrypted_message(
                &mut self.peer,
                channel,
                id,
                body,
                control,
            )?);
        }
        self.session.receive(&bytes, NOW)?;
        Ok(())
    }

    pub fn open(&mut self, channel: u8) -> TestResult {
        self.receive(channel, 8, &[8, 0], true)
    }

    pub fn start_audio(&mut self, sink: AudioSinkKind) -> TestResult {
        let _reply = self
            .session
            .command(sink.command(AudioCommand::Start(AUDIO_CHANNEL_FORMAT)), NOW)
            .map_err(|_| TestError::ExpectedFailure)?;
        Ok(())
    }

    pub fn sent(&mut self) -> TestResult<Vec<SentMessage>> {
        let output = self.session.take_output();
        let mut messages = Vec::new();
        for frame in decode_wire(&output) {
            let payload = if frame.flags & 0x08 == 0 {
                frame.payload
            } else {
                decrypt_records(&mut self.peer, &frame.payload)?
            };
            assert!(payload.len() >= 2);
            messages.push(SentMessage {
                channel: frame.channel,
                flags: frame.flags,
                id: u16::from_be_bytes([payload[0], payload[1]]),
                body: payload[2..].to_vec(),
            });
        }
        Ok(messages)
    }
}

fn client_config(certificate: CertificateDer<'static>) -> TestResult<Arc<ClientConfig>> {
    let mut roots = RootCertStore::empty();
    roots.add(certificate)?;
    let config =
        ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .with_protocol_versions(&[&rustls::version::TLS12])?
            .with_root_certificates(roots)
            .with_no_client_auth();
    Ok(Arc::new(config))
}

fn server_name() -> TestResult<ServerName<'static>> {
    Ok(ServerName::try_from("librehup.local")?)
}

fn version_request() -> TestResult<Vec<u8>> {
    plaintext_message(0, 1, &[0, 1, 0, 7])
}

fn plaintext_message(channel: u8, id: u16, body: &[u8]) -> TestResult<Vec<u8>> {
    let mut payload = id.to_be_bytes().to_vec();
    payload.extend_from_slice(body);
    let length = u16::try_from(payload.len())?;
    let mut wire = vec![channel, 0x03];
    wire.extend_from_slice(&length.to_be_bytes());
    wire.extend_from_slice(&payload);
    Ok(wire)
}

fn drive_tls(
    session: &mut Session<TestProjection, VehicleServiceError>,
    peer: &mut ClientConnection,
) -> TestResult {
    let mut client_records = Vec::new();
    let _bytes_written = peer.write_tls(&mut client_records)?;
    loop {
        let was_handshaking = peer.is_handshaking();
        let consumed_input = !client_records.is_empty();
        if consumed_input {
            session.receive(&plaintext_message(0, 3, &client_records)?, NOW)?;
        }
        let output = session.take_output();
        let produced_output = !output.is_empty();
        let mut decoder = Decoder::default();
        let mut assembler = Assembler::default();
        decoder.push(&output);
        while let Some(frame) = decoder.next_frame()? {
            if let Some(message) = assembler.push(frame)? {
                assert_eq!(message.id(), 3);
                let mut records = message.body();
                while !records.is_empty() {
                    let _bytes_read = peer.read_tls(&mut records)?;
                    let _state = peer.process_new_packets()?;
                }
            }
        }
        client_records = Vec::new();
        let _bytes_written = peer.write_tls(&mut client_records)?;
        if !peer.is_handshaking() && client_records.is_empty() {
            assert_eq!(
                peer.protocol_version(),
                Some(rustls::ProtocolVersion::TLSv1_2)
            );
            return Ok(());
        }
        let changed_handshake_state = was_handshaking != peer.is_handshaking();
        if !consumed_input
            && !produced_output
            && client_records.is_empty()
            && !changed_handshake_state
        {
            return Err(TestError::HandshakeStalled);
        }
    }
}

fn encrypted_message(
    peer: &mut ClientConnection,
    channel: u8,
    id: u16,
    body: &[u8],
    control: bool,
) -> TestResult<Vec<u8>> {
    let mut payload = id.to_be_bytes().to_vec();
    payload.extend_from_slice(body);
    peer.writer().write_all(&payload)?;
    let mut encrypted = Vec::new();
    while peer.wants_write() {
        let _bytes_written = peer.write_tls(&mut encrypted)?;
    }
    let length = u16::try_from(encrypted.len())?;
    let mut wire = vec![channel, if control { 0x0f } else { 0x0b }];
    wire.extend_from_slice(&length.to_be_bytes());
    wire.extend_from_slice(&encrypted);
    Ok(wire)
}

pub struct SentMessage {
    pub channel: u8,
    pub flags: u8,
    pub id: u16,
    pub body: Vec<u8>,
}

struct WireFrame {
    channel: u8,
    flags: u8,
    payload: Vec<u8>,
}

fn decode_wire(mut bytes: &[u8]) -> Vec<WireFrame> {
    let mut frames = Vec::new();
    while !bytes.is_empty() {
        assert!(bytes.len() >= 4);
        let flags = bytes[1];
        let header = if flags & 3 == 1 { 8 } else { 4 };
        assert!(bytes.len() >= header);
        let length = usize::from(u16::from_be_bytes([bytes[2], bytes[3]]));
        assert!(bytes.len() >= header + length);
        frames.push(WireFrame {
            channel: bytes[0],
            flags,
            payload: bytes[header..header + length].to_vec(),
        });
        bytes = &bytes[header + length..];
    }
    frames
}

fn decrypt_records(peer: &mut ClientConnection, bytes: &[u8]) -> TestResult<Vec<u8>> {
    let mut records = bytes;
    while !records.is_empty() {
        let _bytes_read = peer.read_tls(&mut records)?;
        let _state = peer.process_new_packets()?;
    }
    let mut plaintext = Vec::new();
    let mut block = [0_u8; 16_384];
    loop {
        match peer.reader().read(&mut block) {
            Ok(0) => break,
            Ok(count) => plaintext.extend_from_slice(&block[..count]),
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => break,
            Err(error) => return Err(error.into()),
        }
    }
    Ok(plaintext)
}
