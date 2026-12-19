// SPDX-License-Identifier: GPL-3.0-only
use std::fmt::{self, Write as _};
use std::io::{Read, Write};
use std::num::TryFromIntError;
use std::sync::Arc;

use librehup_aap_protocol::{
    Assembler, Decoder, Error, Identity, Link, LinkError, Message, RouterError, Setup, SetupError,
    SetupEvent,
};
use rustls::pki_types::{CertificateDer, InvalidDnsNameError, PrivatePkcs8KeyDer, ServerName};
use rustls::{ClientConfig, ClientConnection, RootCertStore};

pub const PRIVATE_KEY: &[u8] = include_bytes!("../fixtures/test-identity-key.der");
const CERTIFICATE: &[u8] = include_bytes!("../fixtures/test-identity-certificate.der");

#[derive(Debug)]
pub struct TestServiceError;

impl fmt::Display for TestServiceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("test service failed")
    }
}

impl std::error::Error for TestServiceError {}

pub enum TestError {
    Setup(SetupError),
    Link(LinkError),
    Router(RouterError<TestServiceError>),
    Framing(Error),
    Tls(rustls::Error),
    Io(std::io::Error),
    Certificate(webpki::Error),
    Dns(InvalidDnsNameError),
    Length(TryFromIntError),
    ExpectedFailure,
    HandshakeStalled,
}

impl fmt::Debug for TestError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Setup(error) => formatter.debug_tuple("Setup").field(error).finish(),
            Self::Link(error) => formatter.debug_tuple("Link").field(error).finish(),
            Self::Router(error) => formatter.debug_tuple("Router").field(error).finish(),
            Self::Framing(error) => formatter.debug_tuple("Framing").field(error).finish(),
            Self::Tls(error) => formatter.debug_tuple("Tls").field(error).finish(),
            Self::Io(error) => formatter.debug_tuple("Io").field(error).finish(),
            Self::Certificate(error) => formatter.debug_tuple("Certificate").field(error).finish(),
            Self::Dns(error) => formatter.debug_tuple("Dns").field(error).finish(),
            Self::Length(error) => formatter.debug_tuple("Length").field(error).finish(),
            Self::ExpectedFailure => formatter.write_str("ExpectedFailure"),
            Self::HandshakeStalled => formatter.write_str("HandshakeStalled"),
        }
    }
}

impl From<SetupError> for TestError {
    fn from(error: SetupError) -> Self {
        Self::Setup(error)
    }
}

impl From<LinkError> for TestError {
    fn from(error: LinkError) -> Self {
        Self::Link(error)
    }
}

impl From<RouterError<TestServiceError>> for TestError {
    fn from(error: RouterError<TestServiceError>) -> Self {
        Self::Router(error)
    }
}

impl From<Error> for TestError {
    fn from(error: Error) -> Self {
        Self::Framing(error)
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

impl From<webpki::Error> for TestError {
    fn from(error: webpki::Error) -> Self {
        Self::Certificate(error)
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

pub type TestResult<T = ()> = Result<T, TestError>;

pub fn identity_fixture() -> TestResult<(Identity, CertificateDer<'static>)> {
    let certificate = CertificateDer::from(CERTIFICATE);
    let identity = Identity::from_der(
        certificate.clone(),
        PrivatePkcs8KeyDer::from(PRIVATE_KEY.to_vec()),
    )?;
    Ok((identity, certificate))
}

pub fn setup_with_peer() -> TestResult<(Setup, ClientConnection)> {
    let (identity, certificate) = identity_fixture()?;
    let setup = Setup::new(&identity)?;
    let peer = ClientConnection::new(client_config(certificate)?, server_name()?)?;
    Ok((setup, peer))
}

pub fn setup_with_resuming_peer() -> TestResult<(Setup, ClientConnection)> {
    let (identity, certificate) = identity_fixture()?;
    let config = client_config(certificate)?;
    let mut initial_setup = Setup::new(&identity)?;
    let mut initial_peer = ClientConnection::new(Arc::clone(&config), server_name()?)?;
    negotiate(&mut initial_setup, usize::MAX)?;
    complete_tls(&mut initial_setup, &mut initial_peer, usize::MAX)?;

    let setup = Setup::new(&identity)?;
    let peer = ClientConnection::new(config, server_name()?)?;
    Ok((setup, peer))
}

pub fn client_config(certificate: CertificateDer<'static>) -> TestResult<Arc<ClientConfig>> {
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
    Ok(ServerName::try_from("receiver.test")?)
}

pub fn version_request(major: u16, minor: u16) -> TestResult<Vec<u8>> {
    let body = [major, minor]
        .into_iter()
        .flat_map(u16::to_be_bytes)
        .collect::<Vec<_>>();
    plaintext_message(0, 1, &body)
}

pub fn plaintext_message(channel: u8, id: u16, body: &[u8]) -> TestResult<Vec<u8>> {
    plaintext_frame(channel, id, false, body)
}

pub fn plaintext_control_message(channel: u8, id: u16, body: &[u8]) -> TestResult<Vec<u8>> {
    plaintext_frame(channel, id, true, body)
}

fn plaintext_frame(channel: u8, id: u16, control: bool, body: &[u8]) -> TestResult<Vec<u8>> {
    let mut payload = Vec::with_capacity(body.len().saturating_add(2));
    payload.extend_from_slice(&id.to_be_bytes());
    payload.extend_from_slice(body);
    let length = u16::try_from(payload.len())?;
    let mut wire = vec![channel, if control { 0x07 } else { 0x03 }];
    wire.extend_from_slice(&length.to_be_bytes());
    wire.extend_from_slice(&payload);
    Ok(wire)
}

pub fn decode_messages(bytes: &[u8]) -> TestResult<Vec<Message>> {
    let mut decoder = Decoder::default();
    let mut assembler = Assembler::default();
    let mut messages = Vec::new();
    decoder.push(bytes);
    while let Some(frame) = decoder.next_frame()? {
        if let Some(message) = assembler.push(frame)? {
            messages.push(message);
        }
    }
    Ok(messages)
}

pub fn receive_chunks(
    setup: &mut Setup,
    bytes: &[u8],
    chunk_size: usize,
) -> Result<Vec<SetupEvent>, SetupError> {
    let mut events = Vec::new();
    for chunk in bytes.chunks(chunk_size) {
        events.extend(setup.receive(chunk)?);
    }
    Ok(events)
}

pub fn negotiate(setup: &mut Setup, chunk_size: usize) -> TestResult {
    let events = receive_chunks(setup, &version_request(1, 7)?, chunk_size)?;
    assert_eq!(
        events,
        [SetupEvent::VersionNegotiated { major: 1, minor: 7 }]
    );
    let _version_response = setup.take_output();
    Ok(())
}

pub fn complete_tls(
    setup: &mut Setup,
    peer: &mut ClientConnection,
    chunk_size: usize,
) -> TestResult {
    let _final_message = drive_tls(setup, peer, chunk_size, None)?;
    Ok(())
}

pub fn finished_with_authentication(
    setup: &mut Setup,
    peer: &mut ClientConnection,
) -> TestResult<Vec<u8>> {
    drive_tls(setup, peer, usize::MAX, Some(&[0, 4, 8, 0]))?.ok_or(TestError::HandshakeStalled)
}

fn drive_tls(
    setup: &mut Setup,
    peer: &mut ClientConnection,
    chunk_size: usize,
    trailing_plaintext: Option<&[u8]>,
) -> TestResult<Option<Vec<u8>>> {
    let mut events = Vec::new();
    let mut client_records = Vec::new();
    let _bytes_written = peer.write_tls(&mut client_records)?;
    for attempt in 0..8 {
        if !client_records.is_empty() {
            if attempt > 0
                && let Some(plaintext) = trailing_plaintext
            {
                let handshake_length = client_records.len();
                peer.writer().write_all(plaintext)?;
                while peer.wants_write() {
                    let _bytes_written = peer.write_tls(&mut client_records)?;
                }
                assert!(client_records.len() > handshake_length);
                return plaintext_message(0, 3, &client_records).map(Some);
            }
            let handshake = plaintext_message(0, 3, &client_records)?;
            events.extend(receive_chunks(setup, &handshake, chunk_size)?);
        }
        for message in decode_messages(&setup.take_output())? {
            assert_eq!(message.id(), 3);
            let mut records = message.body();
            while !records.is_empty() {
                let _bytes_read = peer.read_tls(&mut records)?;
                let _state = peer.process_new_packets()?;
            }
        }
        client_records = Vec::new();
        let _bytes_written = peer.write_tls(&mut client_records)?;
        if !peer.is_handshaking() && client_records.is_empty() {
            assert_eq!(events, []);
            assert_eq!(
                peer.protocol_version(),
                Some(rustls::ProtocolVersion::TLSv1_2)
            );
            return Ok(None);
        }
    }
    Err(TestError::HandshakeStalled)
}

pub fn encrypted_message(
    peer: &mut ClientConnection,
    channel: u8,
    id: u16,
    body: &[u8],
) -> TestResult<Vec<u8>> {
    encrypted_frame(peer, channel, id, false, body)
}

pub fn encrypted_control_message(
    peer: &mut ClientConnection,
    channel: u8,
    id: u16,
    body: &[u8],
) -> TestResult<Vec<u8>> {
    encrypted_frame(peer, channel, id, true, body)
}

fn encrypted_frame(
    peer: &mut ClientConnection,
    channel: u8,
    id: u16,
    control: bool,
    body: &[u8],
) -> TestResult<Vec<u8>> {
    let encrypted = encrypt_message(peer, id, body)?;
    let length = u16::try_from(encrypted.len())?;
    let mut wire = vec![channel, if control { 0x0f } else { 0x0b }];
    wire.extend_from_slice(&length.to_be_bytes());
    wire.extend_from_slice(&encrypted);
    Ok(wire)
}

pub fn encrypted_fragments(
    peer: &mut ClientConnection,
    channel: u8,
    id: u16,
    body: &[u8],
    split: usize,
    declared_total: u32,
) -> TestResult<Vec<u8>> {
    let encrypted = encrypt_message(peer, id, body)?;
    assert!(split < encrypted.len());
    let first_length = u16::try_from(split)?;
    let last_length = u16::try_from(encrypted.len() - split)?;
    let mut wire = vec![channel, 0x09];
    wire.extend_from_slice(&first_length.to_be_bytes());
    wire.extend_from_slice(&declared_total.to_be_bytes());
    wire.extend_from_slice(&encrypted[..split]);
    wire.extend_from_slice(&[channel, 0x0a]);
    wire.extend_from_slice(&last_length.to_be_bytes());
    wire.extend_from_slice(&encrypted[split..]);
    Ok(wire)
}

fn encrypt_message(peer: &mut ClientConnection, id: u16, body: &[u8]) -> TestResult<Vec<u8>> {
    let mut payload = Vec::new();
    payload.extend_from_slice(&id.to_be_bytes());
    payload.extend_from_slice(body);
    peer.writer().write_all(&payload)?;
    let mut encrypted = Vec::new();
    while peer.wants_write() {
        let _bytes_written = peer.write_tls(&mut encrypted)?;
    }
    Ok(encrypted)
}

pub struct WireFrame {
    pub channel: u8,
    pub flags: u8,
    pub total: Option<u32>,
    pub payload: Vec<u8>,
}

pub fn decode_wire(bytes: &[u8]) -> Vec<WireFrame> {
    let mut frames = Vec::new();
    let mut remaining = bytes;
    while !remaining.is_empty() {
        assert!(remaining.len() >= 4);
        let flags = remaining[1];
        let header = if flags & 3 == 1 { 8 } else { 4 };
        assert!(remaining.len() >= header);
        let length = usize::from(u16::from_be_bytes([remaining[2], remaining[3]]));
        assert!(remaining.len() >= header + length);
        let total = (header == 8)
            .then(|| u32::from_be_bytes([remaining[4], remaining[5], remaining[6], remaining[7]]));
        frames.push(WireFrame {
            channel: remaining[0],
            flags,
            total,
            payload: remaining[header..header + length].to_vec(),
        });
        remaining = &remaining[header + length..];
    }
    frames
}

pub fn decrypt_records(peer: &mut ClientConnection, bytes: &[u8]) -> TestResult<Vec<u8>> {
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

pub fn authenticated_link() -> TestResult<(Link, ClientConnection)> {
    let (mut setup, mut peer) = setup_with_peer()?;
    negotiate(&mut setup, usize::MAX)?;
    complete_tls(&mut setup, &mut peer, usize::MAX)?;
    let authentication = encrypted_message(&mut peer, 0, 4, &[8, 0])?;
    assert_eq!(
        setup.receive(&authentication)?,
        [SetupEvent::ReadyForDiscovery]
    );
    Ok((into_link(setup)?, peer))
}

pub fn into_link(setup: Setup) -> TestResult<Link> {
    setup
        .into_authenticated()
        .map(librehup_aap_protocol::AuthenticatedSetup::into_link)
        .map_err(|_| TestError::ExpectedFailure)
}

pub fn expect_failure<T, E>(result: Result<T, E>) -> TestResult<E> {
    match result {
        Err(error) => Ok(error),
        Ok(_) => Err(TestError::ExpectedFailure),
    }
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut output, byte| {
        let _formatted = write!(output, "{byte:02x}");
        output
    })
}
