// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::{self, JoinHandle};

use librehup_wireless_transport::{
    AccessPoint, BluetoothAddress, BluetoothError, BootstrapMessageDetails, BridgeBuffers,
    BridgeSocket, ConnectError, ConnectionStage, FailureReason, Frequency, InterfaceName,
    NetworkBlocks, NetworkRequestError, PathEnd, PathNote, PathObserver, PathStopped, Platform,
    ProjectionAddress, RouteKind, ServiceUuid, SetupStatus, SocketBinding, VehicleNetwork,
    VehicleNetworkBlock, VehicleNetworkState, Vpn, VpnRoute, WirelessConnection, WirelessStage,
    dial, join_remembered, listen,
};

const VERSION_REQUEST: &[u8] = &[0x08, 0x01, 0x10, 0x00, 0x20, 0xbc, 0x28];
const START: &[u8] = &[
    0x0a, 0x09, b'1', b'9', b'2', b'.', b'0', b'.', b'2', b'.', b'1', 0x10, 0xa8, 0x29,
];
const INFO: &[u8] = &[
    0x0a, 0x07, b't', b'e', b's', b't', b'-', b'a', b'p', 0x12, 0x0b, b'f', b'i', b'x', b't', b'u',
    b'r', b'e', b'-', b'k', b'e', b'y', 0x1a, 0x11, b'0', b'2', b':', b'0', b'0', b':', b'0', b'0',
    b':', b'0', b'0', b':', b'0', b'0', b':', b'0', b'1', 0x20, 0x08, 0x28, 0x01,
];
const PING: &[u8] = &[0x08, 0x2a];
const WIFI_NOT_STARTED: &[u8] = &[
    0x18, 0xfa, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01,
];
const PROJECTION_ALREADY_STARTED: &[u8] = &[
    0x18, 0xfc, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01,
];
const VEHICLE_WIFI_DISABLED: &[u8] = &[
    0x18, 0xfb, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01,
];
const VEHICLE_WIFI_NETWORK_UNAVAILABLE: &[u8] = &[
    0x18, 0xf5, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01,
];
const CHECK_PHONE: &[u8] = &[
    0x08, 0xf7, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01,
];

struct Vehicle {
    socket: BridgeSocket,
    thread: Option<JoinHandle<io::Result<()>>>,
}

impl Drop for Vehicle {
    fn drop(&mut self) {
        let _closed_stream_needs_no_shutdown = self.socket.shutdown(Shutdown::Both);
        if let Some(thread) = self.thread.take() {
            let _vehicle_ended_by_the_test_that_dropped_it = thread.join();
        }
    }
}

struct Network(u64);

#[derive(Debug)]
enum FakeError {
    Io(io::Error),
    WifiRefused,
    ProjectionRefused,
}

impl Display for FakeError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(_) => formatter.write_str("fake I/O failure"),
            Self::WifiRefused => formatter.write_str("fake Wi-Fi refusal"),
            Self::ProjectionRefused => formatter.write_str("fake projection refusal"),
        }
    }
}

impl StdError for FakeError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::WifiRefused | Self::ProjectionRefused => None,
        }
    }
}

impl From<io::Error> for FakeError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Fault {
    Unpaired,
    BridgeClosed,
    RejectedFrequency,
    WifiRefused,
    ProjectionRefused,
}

struct FakePlatform {
    order: Vec<&'static str>,
    service: Option<ServiceUuid>,
    vehicle_address: Option<String>,
    ssid: Option<String>,
    passphrase: Option<String>,
    bssid: Option<String>,
    frequencies: Vec<Option<Frequency>>,
    endpoint: Option<ProjectionAddress>,
    network_handle: Option<u64>,
    binding: Option<SocketBinding>,
    fault: Option<Fault>,
    vehicle_network: VehicleNetworkState,
    vehicle_setup: Vec<u8>,
    projection_answer: &'static [u8],
    pong: Receiver<Vec<u8>>,
    pong_sender: Sender<Vec<u8>>,
    status: Receiver<Vec<u8>>,
    status_sender: Sender<Vec<u8>>,
    server: Option<JoinHandle<io::Result<()>>>,
}

impl FakePlatform {
    fn new() -> Self {
        let (pong_sender, pong) = channel();
        let (status_sender, status) = channel();
        Self {
            order: Vec::new(),
            service: None,
            vehicle_address: None,
            ssid: None,
            passphrase: None,
            bssid: None,
            frequencies: Vec::new(),
            endpoint: None,
            network_handle: None,
            binding: None,
            fault: None,
            vehicle_network: VehicleNetworkState {
                blocks: NetworkBlocks::default(),
                can_bypass_vpn: false,
                vpn: Vpn::Absent,
                interface: InterfaceName::new("wlan1".to_owned()),
            },
            vehicle_setup: vehicle_setup(VehicleWifi::Started),
            projection_answer: b"vehicle",
            pong,
            pong_sender,
            status,
            status_sender,
            server: None,
        }
    }

    fn with_vehicle_wifi(vehicle_wifi: VehicleWifi) -> Self {
        let mut platform = Self::new();
        platform.vehicle_setup = vehicle_setup(vehicle_wifi);
        platform
    }

    fn open_bluetooth(
        &mut self,
        how: &'static str,
        vehicle: &BluetoothAddress,
        service: ServiceUuid,
        bridge: BridgeSocket,
    ) -> Result<Vehicle, BluetoothError<FakeError>> {
        self.order.push(how);
        match self.fault {
            Some(Fault::Unpaired) => return Err(BluetoothError::NotPaired),
            Some(Fault::BridgeClosed) => {
                return Err(BluetoothError::Platform(FakeError::Io(io::Error::from(
                    io::ErrorKind::ConnectionAborted,
                ))));
            }
            Some(Fault::RejectedFrequency | Fault::WifiRefused | Fault::ProjectionRefused)
            | None => {}
        }
        self.vehicle_address = Some(vehicle.as_str().to_owned());
        self.service = Some(service);
        let opened = || -> io::Result<Vehicle> {
            let shutdown = bridge.try_clone()?;
            let pong = self.pong_sender.clone();
            let status = self.status_sender.clone();
            let setup = self.vehicle_setup.clone();
            let thread = thread::Builder::new()
                .spawn(move || run_vehicle(&bridge, &setup, &pong, &status))?;
            Ok(Vehicle {
                socket: shutdown,
                thread: Some(thread),
            })
        };
        opened().map_err(|error| BluetoothError::Platform(FakeError::Io(error)))
    }
}

impl Platform for FakePlatform {
    type BluetoothLease = Vehicle;
    type NetworkLease = Network;
    type Error = FakeError;

    fn dial_bluetooth(
        &mut self,
        vehicle: &BluetoothAddress,
        service: ServiceUuid,
        bridge: BridgeSocket,
        _buffers: BridgeBuffers,
    ) -> Result<Self::BluetoothLease, BluetoothError<Self::Error>> {
        self.open_bluetooth("dial", vehicle, service, bridge)
    }

    fn listen_bluetooth(
        &mut self,
        vehicle: &BluetoothAddress,
        service: ServiceUuid,
        bridge: BridgeSocket,
        _buffers: BridgeBuffers,
    ) -> Result<Self::BluetoothLease, BluetoothError<Self::Error>> {
        self.open_bluetooth("listen", vehicle, service, bridge)
    }

    fn request_network(
        &mut self,
        access_point: &AccessPoint,
        frequency: Option<Frequency>,
    ) -> Result<Self::NetworkLease, NetworkRequestError<Self::Error>> {
        self.order.push("wifi");
        self.ssid = Some(access_point.ssid().to_owned());
        self.passphrase = Some(access_point.passphrase().as_str().to_owned());
        self.bssid = access_point
            .bssid()
            .map(|address| address.as_str().to_owned());
        self.frequencies.push(frequency);
        if self.fault == Some(Fault::RejectedFrequency) && frequency.is_some() {
            Err(NetworkRequestError::FrequencyRejected)
        } else if self.fault == Some(Fault::WifiRefused) {
            Err(NetworkRequestError::Platform(FakeError::WifiRefused))
        } else {
            Ok(Network(42))
        }
    }

    fn vehicle_network(
        &mut self,
        _network: &Self::NetworkLease,
        _endpoint: ProjectionAddress,
    ) -> Result<VehicleNetworkState, Self::Error> {
        Ok(self.vehicle_network.clone())
    }

    fn connect_projection(
        &mut self,
        endpoint: ProjectionAddress,
        network: &Self::NetworkLease,
        binding: &SocketBinding,
    ) -> Result<TcpStream, Self::Error> {
        self.order.push("projection");
        self.endpoint = Some(endpoint);
        self.network_handle = Some(network.0);
        self.binding = Some(binding.clone());
        if self.fault == Some(Fault::ProjectionRefused) {
            return Err(FakeError::ProjectionRefused);
        }
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let address = listener.local_addr()?;
        let answer = self.projection_answer;
        self.server = Some(thread::Builder::new().spawn(move || {
            let (mut stream, _) = listener.accept()?;
            stream.write_all(answer)?;
            if answer.is_empty() {
                return Ok(());
            }
            let mut phone = [0; 5];
            stream.read_exact(&mut phone)?;
            assert_eq!(&phone, b"phone");
            Ok(())
        })?);
        Ok(TcpStream::connect(address)?)
    }
}

#[derive(Default)]
struct Observed {
    stages: Vec<WirelessStage>,
    notes: Vec<PathNote>,
    claims: usize,
    claim_stages: Vec<Option<WirelessStage>>,
    claim_stage_counts: Vec<usize>,
    claim_note_counts: Vec<usize>,
    refuses: bool,
    stopped: bool,
}

impl PathObserver for Observed {
    fn stage(&mut self, stage: WirelessStage) {
        self.stages.push(stage);
    }

    fn note(&mut self, note: PathNote) {
        self.notes.push(note);
    }

    fn claim(&mut self) -> Result<(), PathStopped> {
        self.claims += 1;
        self.claim_stages.push(self.stages.last().copied());
        self.claim_stage_counts.push(self.stages.len());
        self.claim_note_counts.push(self.notes.len());
        if self.refuses {
            Err(PathStopped)
        } else {
            Ok(())
        }
    }

    fn stopped(&self) -> bool {
        self.stopped
    }
}

#[derive(Clone, Copy)]
enum VehicleWifi {
    Started,
    NotStarted,
    Refusing(&'static [u8]),
}

fn vehicle_setup(vehicle_wifi: VehicleWifi) -> Vec<u8> {
    let mut setup = frame(4, VERSION_REQUEST);
    match vehicle_wifi {
        VehicleWifi::Started => setup.extend(frame(1, START)),
        VehicleWifi::NotStarted => {
            setup.extend(frame(7, &[START, WIFI_NOT_STARTED].concat()));
            setup.extend(frame(7, START));
        }
        VehicleWifi::Refusing(status) => {
            setup.extend(frame(7, &[START, status].concat()));
            return setup;
        }
    }
    setup.extend(frame(3, INFO));
    setup.extend(frame(8, PING));
    setup
}

fn run_vehicle(
    socket: &BridgeSocket,
    setup: &[u8],
    pong: &Sender<Vec<u8>>,
    status: &Sender<Vec<u8>>,
) -> io::Result<()> {
    socket.send(setup)?;
    loop {
        let (id, payload) = read_frame(socket)?;
        match id {
            9 if payload == PING => pong.send(payload).map_err(io::Error::other)?,
            6 => {
                status.send(payload).map_err(io::Error::other)?;
                return Ok(());
            }
            _ => {}
        }
    }
}

fn frame(id: u16, payload: &[u8]) -> Vec<u8> {
    let mut framed = Vec::new();
    let Ok(length) = u16::try_from(payload.len()) else {
        panic!("test frame is too long");
    };
    framed.extend(length.to_be_bytes());
    framed.extend(id.to_be_bytes());
    framed.extend(payload);
    framed
}

fn read_frame(socket: &BridgeSocket) -> io::Result<(u16, Vec<u8>)> {
    let mut packet = vec![0_u8; 4 + usize::from(u16::MAX)];
    let count = socket.recv(&mut packet)?;
    if count < 4 {
        return Err(io::Error::from(io::ErrorKind::UnexpectedEof));
    }
    let length = usize::from(u16::from_be_bytes([packet[0], packet[1]]));
    let id = u16::from_be_bytes([packet[2], packet[3]]);
    if count != 4 + length {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("expected single frame of {} bytes, got {count}", 4 + length),
        ));
    }
    Ok((id, packet[4..count].to_vec()))
}

fn vehicle_address() -> BluetoothAddress {
    match BluetoothAddress::new("02:00:00:00:00:01") {
        Ok(address) => address,
        Err(error) => panic!("invalid test address: {error}"),
    }
}

fn dial_observed(
    platform: &mut FakePlatform,
    observed: &mut Observed,
) -> Result<WirelessConnection<FakePlatform>, PathEnd<FakeError>> {
    dial(platform, &vehicle_address(), observed)
}

fn failure<T>(result: Result<T, PathEnd<FakeError>>) -> ConnectError<FakeError> {
    match result {
        Ok(_) => panic!("the path connected"),
        Err(PathEnd::Stopped) => panic!("the path stopped"),
        Err(PathEnd::Failed(error)) => error,
    }
}

fn exchange_projection(
    connection: &mut WirelessConnection<FakePlatform>,
    platform: &mut FakePlatform,
) {
    connection.write_all(b"phone").unwrap_or_else(|error| {
        panic!("cannot write projection bytes: {error}");
    });
    let mut received = [0; 7];
    connection
        .read_exact(&mut received)
        .unwrap_or_else(|error| {
            panic!("cannot read projection bytes: {error}");
        });
    assert_eq!(&received, b"vehicle");
    if let Some(server) = platform.server.take() {
        match server.join() {
            Ok(Ok(())) => {}
            Ok(Err(error)) => panic!("projection server failed: {error}"),
            Err(payload) => panic!("projection server panicked: {payload:?}"),
        }
    }
}

fn remembered_network() -> VehicleNetwork {
    let Some(access_point) = AccessPoint::new(
        "test-ap".to_owned(),
        "fixture-key".to_owned(),
        Some("02:00:00:00:00:01".to_owned()),
        librehup_wireless_transport::SecurityMode::Wpa2Personal,
    ) else {
        panic!("the test access point is invalid");
    };
    let Ok(endpoint) = ProjectionAddress::new("192.0.2.1", 5288) else {
        panic!("the test endpoint is invalid");
    };
    VehicleNetwork::new(access_point, endpoint, Some(Frequency::new(5180)))
}

#[test]
fn a_dial_connects_in_order_answers_control_and_exposes_bidirectional_tcp() {
    let mut platform = FakePlatform::new();
    let mut observed = Observed::default();
    let mut connection = match dial_observed(&mut platform, &mut observed) {
        Ok(connection) => connection,
        Err(error) => panic!("wireless connection failed: {error}"),
    };

    assert_eq!(
        observed.stages,
        [
            WirelessStage::Bluetooth,
            WirelessStage::WifiDetails,
            WirelessStage::WifiJoin,
            WirelessStage::Projection,
        ]
    );
    assert_eq!(platform.order, ["dial", "wifi", "projection"]);
    assert_eq!(platform.service, Some(ServiceUuid::AAP_BOOTSTRAP));
    assert_eq!(
        platform.vehicle_address.as_deref(),
        Some("02:00:00:00:00:01")
    );
    assert_eq!(platform.ssid.as_deref(), Some("test-ap"));
    assert_eq!(platform.passphrase.as_deref(), Some("fixture-key"));
    assert_eq!(platform.bssid.as_deref(), Some("02:00:00:00:00:01"));
    assert_eq!(
        platform
            .frequencies
            .iter()
            .map(|frequency| frequency.map(Frequency::megahertz))
            .collect::<Vec<_>>(),
        [Some(5180)]
    );
    assert_eq!(platform.network_handle, Some(42));
    assert_eq!(platform.binding, Some(SocketBinding::Network));
    assert_eq!(
        platform.endpoint.map(ProjectionAddress::socket_addr),
        Some(std::net::SocketAddr::from(([192, 0, 2, 1], 5288)))
    );
    assert_eq!(platform.pong.recv(), Ok(PING.to_vec()));
    assert_eq!(platform.status.recv(), Ok(vec![0x08, 0x00]));
    assert_eq!(observed.claims, 1);
    assert_eq!(observed.notes.len(), 11);
    assert!(matches!(
        observed.notes[0],
        PathNote::BootstrapMessage {
            id: 4,
            details: BootstrapMessageDetails::Version { length, version },
        } if length == VERSION_REQUEST.len() && version.to_string() == "1.0"
    ));
    assert_eq!(
        observed.notes[1..],
        [
            PathNote::BootstrapSent {
                id: 5,
                payload_len: 15,
            },
            PathNote::BootstrapSent {
                id: 1,
                payload_len: 0,
            },
            PathNote::BootstrapMessage {
                id: 1,
                details: BootstrapMessageDetails::Length(START.len()),
            },
            PathNote::BootstrapSent {
                id: 2,
                payload_len: 0,
            },
            PathNote::BootstrapSent {
                id: 7,
                payload_len: 2,
            },
            PathNote::BootstrapMessage {
                id: 3,
                details: BootstrapMessageDetails::Redacted,
            },
            PathNote::NetworkRequested,
            PathNote::NetworkAvailable,
            PathNote::TcpConnected,
            PathNote::FirstProjectionBytes,
        ]
    );
    assert_eq!(connection.vehicle_network(), &remembered_network());

    exchange_projection(&mut connection, &mut platform);
}

#[test]
fn a_vehicle_that_dials_the_device_runs_the_same_setup_over_the_listening_socket() {
    let mut platform = FakePlatform::new();
    let mut observed = Observed::default();
    let mut connection = match listen(&mut platform, &vehicle_address(), &mut observed) {
        Ok(connection) => connection,
        Err(error) => panic!("wireless connection failed: {error}"),
    };

    assert_eq!(platform.order, ["listen", "wifi", "projection"]);
    assert_eq!(observed.claims, 1);
    exchange_projection(&mut connection, &mut platform);
}

#[test]
fn the_remembered_wifi_joins_without_bluetooth_and_claims_the_vehicle_on_its_first_bytes() {
    let mut platform = FakePlatform::new();
    let mut observed = Observed::default();
    let mut connection = match join_remembered(&mut platform, &remembered_network(), &mut observed)
    {
        Ok(connection) => connection,
        Err(error) => panic!("remembered Wi-Fi failed: {error}"),
    };

    assert_eq!(platform.order, ["wifi", "projection"]);
    assert_eq!(
        observed.stages,
        [WirelessStage::WifiJoin, WirelessStage::Projection]
    );
    assert_eq!(
        observed.notes,
        [
            PathNote::NetworkRequested,
            PathNote::NetworkAvailable,
            PathNote::TcpConnected,
            PathNote::FirstProjectionBytes,
        ]
    );
    assert_eq!(observed.claims, 1);
    assert_eq!(platform.vehicle_address, None);
    exchange_projection(&mut connection, &mut platform);
}

#[test]
fn a_remembered_endpoint_that_closes_before_its_first_bytes_never_claims_the_vehicle() {
    let mut platform = FakePlatform::new();
    platform.projection_answer = b"";
    let mut observed = Observed::default();
    let error = failure(join_remembered(
        &mut platform,
        &remembered_network(),
        &mut observed,
    ));

    assert!(matches!(
        error,
        ConnectError::Stage {
            stage: ConnectionStage::ProjectionClosed,
            status_report: None,
        }
    ));
    assert_eq!(error.reason(), FailureReason::ConnectionFailed);
    assert_eq!(observed.claims, 0);
}

#[test]
fn a_stopped_path_whose_socket_closes_before_the_first_bytes_reports_the_stop() {
    let mut platform = FakePlatform::new();
    platform.projection_answer = b"";
    let mut observed = Observed {
        stopped: true,
        ..Observed::default()
    };

    let ended = join_remembered(&mut platform, &remembered_network(), &mut observed);

    assert!(matches!(ended, Err(PathEnd::Stopped)));
    assert_eq!(observed.claims, 0);
}

#[test]
fn a_dial_stopped_before_its_bridge_opened_reports_the_stop_and_not_the_platform_failure() {
    let mut platform = FakePlatform::new();
    platform.fault = Some(Fault::BridgeClosed);
    let mut observed = Observed {
        stopped: true,
        ..Observed::default()
    };

    assert!(matches!(
        dial_observed(&mut platform, &mut observed),
        Err(PathEnd::Stopped)
    ));
}

#[test]
fn a_path_whose_claim_is_refused_stops_before_it_requests_the_vehicle_network() {
    let mut platform = FakePlatform::new();
    let mut observed = Observed {
        refuses: true,
        ..Observed::default()
    };
    let ended = dial_observed(&mut platform, &mut observed);

    assert!(matches!(ended, Err(PathEnd::Stopped)));
    assert_eq!(platform.order, ["dial"]);
    assert_eq!(observed.claims, 1);
}

#[test]
fn an_unpaired_vehicle_is_a_failure_a_person_fixes() {
    let mut platform = FakePlatform::new();
    platform.fault = Some(Fault::Unpaired);
    let mut observed = Observed::default();
    let error = failure(dial_observed(&mut platform, &mut observed));

    assert!(matches!(
        error,
        ConnectError::Bluetooth(BluetoothError::NotPaired)
    ));
    assert_eq!(error.reason(), FailureReason::VehicleNotPaired);
    assert!(error.reason().needs_person());
}

#[test]
fn a_vehicle_that_refuses_to_start_ends_the_attempt_as_one_to_retry() {
    for (status, expected) in [
        (
            PROJECTION_ALREADY_STARTED,
            FailureReason::ProjectionAlreadyStarted,
        ),
        (VEHICLE_WIFI_DISABLED, FailureReason::VehicleWifiDisabled),
        (
            VEHICLE_WIFI_NETWORK_UNAVAILABLE,
            FailureReason::ConnectionFailed,
        ),
    ] {
        let mut platform = FakePlatform::new();
        platform.vehicle_setup = vehicle_setup(VehicleWifi::Refusing(status));
        let mut observed = Observed::default();
        let error = failure(dial_observed(&mut platform, &mut observed));

        assert_eq!(error.reason(), expected);
        assert!(!error.reason().needs_person());
        assert_eq!(platform.order, ["dial"]);
    }
}

#[test]
fn a_vpn_on_the_device_is_reported_to_the_vehicle_and_needs_a_person() {
    for (vehicle_network, block, reason) in [
        (
            VehicleNetworkState {
                blocks: NetworkBlocks::default(),
                can_bypass_vpn: false,
                vpn: Vpn::Applies {
                    routes_to_vehicle: vec![VpnRoute {
                        prefix_length: 0,
                        kind: RouteKind::Unicast,
                    }],
                },
                interface: InterfaceName::new("wlan1".to_owned()),
            },
            VehicleNetworkBlock::VpnCoversVehicle,
            FailureReason::VpnCoversVehicle,
        ),
        (
            VehicleNetworkState {
                blocks: NetworkBlocks {
                    lockdown_vpn: true,
                    other_restriction: false,
                },
                can_bypass_vpn: false,
                vpn: Vpn::Absent,
                interface: InterfaceName::new("wlan1".to_owned()),
            },
            VehicleNetworkBlock::VpnRequired,
            FailureReason::VpnRequired,
        ),
    ] {
        let mut platform = FakePlatform::new();
        platform.vehicle_network = vehicle_network;
        let mut observed = Observed::default();
        let error = failure(dial_observed(&mut platform, &mut observed));

        assert!(matches!(
            &error,
            ConnectError::Stage {
                stage: ConnectionStage::Blocked(blocked),
                status_report: None,
            } if *blocked == block
        ));
        assert_eq!(error.reason(), reason);
        assert!(reason.needs_person());
        assert_eq!(platform.order, ["dial", "wifi"]);
        assert_eq!(platform.status.recv(), Ok(CHECK_PHONE.to_vec()));
    }
}

#[test]
fn a_vpn_that_leaves_the_vehicle_alone_binds_the_socket_to_the_vehicle_interface() {
    let mut platform = FakePlatform::new();
    platform.vehicle_network.vpn = Vpn::Applies {
        routes_to_vehicle: Vec::new(),
    };
    let mut observed = Observed::default();
    let mut connection = match dial_observed(&mut platform, &mut observed) {
        Ok(connection) => connection,
        Err(error) => panic!("wireless connection failed: {error}"),
    };

    assert_eq!(
        platform.binding,
        InterfaceName::new("wlan1".to_owned()).map(SocketBinding::InterfaceThenNetwork)
    );
    exchange_projection(&mut connection, &mut platform);
}

#[test]
fn rejected_frequency_is_retried_without_the_preference() {
    let mut platform = FakePlatform::new();
    platform.fault = Some(Fault::RejectedFrequency);
    let mut observed = Observed::default();
    let mut connection = match dial_observed(&mut platform, &mut observed) {
        Ok(connection) => connection,
        Err(error) => panic!("wireless connection failed: {error}"),
    };

    assert_eq!(platform.order, ["dial", "wifi", "wifi", "projection"]);
    assert_eq!(
        platform
            .frequencies
            .iter()
            .map(|frequency| frequency.map(Frequency::megahertz))
            .collect::<Vec<_>>(),
        [Some(5180), None]
    );
    exchange_projection(&mut connection, &mut platform);
}

#[test]
fn wifi_failure_is_typed_reported_and_free_of_credentials() {
    let mut platform = FakePlatform::new();
    platform.fault = Some(Fault::WifiRefused);
    let mut observed = Observed::default();
    let error = failure(dial_observed(&mut platform, &mut observed));

    assert!(matches!(
        error,
        ConnectError::Stage {
            stage: ConnectionStage::Wifi(FakeError::WifiRefused),
            status_report: None,
        }
    ));
    assert_eq!(error.reason(), FailureReason::WifiNotJoined);
    assert!(!error.reason().needs_person());
    assert_eq!(platform.order, ["dial", "wifi"]);
    assert_eq!(observed.stages.last(), Some(&WirelessStage::WifiJoin));
    assert_eq!(
        platform.status.recv(),
        Ok(vec![
            0x08, 0xf5, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01,
        ])
    );
    let formatted = format!("{error:?} {error}");
    for private in ["test-ap", "fixture-key", "02:00:00:00:00:01"] {
        assert!(!formatted.contains(private));
    }
}

#[test]
fn projection_failure_is_typed_and_reported() {
    let mut platform = FakePlatform::new();
    platform.fault = Some(Fault::ProjectionRefused);
    let mut observed = Observed::default();
    let error = failure(dial_observed(&mut platform, &mut observed));

    assert!(matches!(
        error,
        ConnectError::Stage {
            stage: ConnectionStage::Projection(FakeError::ProjectionRefused),
            status_report: None,
        }
    ));
    assert_eq!(observed.stages.last(), Some(&WirelessStage::Projection));
    assert_eq!(platform.order, ["dial", "wifi", "projection"]);
    assert_eq!(platform.status.recv(), Ok(CHECK_PHONE.to_vec()));
}

#[test]
fn a_vehicle_that_starts_its_wifi_first_reports_the_vehicle_wifi_stage() {
    let mut platform = FakePlatform::new();
    platform.vehicle_setup = vehicle_setup(VehicleWifi::NotStarted);
    let mut observed = Observed::default();
    let mut connection = match dial_observed(&mut platform, &mut observed) {
        Ok(connection) => connection,
        Err(error) => panic!("wireless connection failed: {error}"),
    };

    assert_eq!(
        observed.stages,
        [
            WirelessStage::Bluetooth,
            WirelessStage::WifiDetails,
            WirelessStage::VehicleWifiStart,
            WirelessStage::WifiDetails,
            WirelessStage::WifiJoin,
            WirelessStage::Projection,
        ]
    );
    assert!(
        observed
            .notes
            .contains(&PathNote::StartResponse(SetupStatus::WifiNotStarted))
    );
    assert!(
        observed
            .notes
            .contains(&PathNote::StartResponse(SetupStatus::Success))
    );
    assert!(observed.notes.contains(&PathNote::VehicleWifiStarting));
    assert_eq!(observed.claims, 1);
    assert_eq!(
        observed.claim_stages,
        [Some(WirelessStage::VehicleWifiStart)]
    );
    exchange_projection(&mut connection, &mut platform);
}

#[test]
fn a_refusing_vehicle_never_claims_ownership_on_version_request() {
    let mut platform =
        FakePlatform::with_vehicle_wifi(VehicleWifi::Refusing(VEHICLE_WIFI_DISABLED));
    let mut observed = Observed::default();
    let error = failure(dial_observed(&mut platform, &mut observed));

    assert_eq!(error.reason(), FailureReason::VehicleWifiDisabled);
    assert_eq!(observed.claims, 0);
}

#[test]
fn listen_claims_on_the_first_bootstrap_frame_while_dial_waits_for_vehicle_wifi_started()
-> Result<(), PathEnd<FakeError>> {
    let mut listen_platform = FakePlatform::with_vehicle_wifi(VehicleWifi::NotStarted);
    let mut listen_observed = Observed::default();
    let mut connection = listen(
        &mut listen_platform,
        &vehicle_address(),
        &mut listen_observed,
    )?;
    assert_eq!(listen_observed.claims, 1);
    assert_eq!(
        listen_observed.claim_stages,
        [Some(WirelessStage::WifiDetails)]
    );
    assert_eq!(listen_observed.claim_stage_counts, [2]);
    assert_eq!(listen_observed.claim_note_counts, [1]);
    exchange_projection(&mut connection, &mut listen_platform);

    let mut dial_platform = FakePlatform::with_vehicle_wifi(VehicleWifi::NotStarted);
    let mut dial_observed = Observed::default();
    let mut connection = dial(&mut dial_platform, &vehicle_address(), &mut dial_observed)?;
    assert_eq!(dial_observed.claims, 1);
    assert_eq!(
        dial_observed.claim_stages,
        [Some(WirelessStage::VehicleWifiStart)]
    );
    assert_eq!(dial_observed.claim_stage_counts, [3]);
    assert_eq!(dial_observed.claim_note_counts, [6]);
    exchange_projection(&mut connection, &mut dial_platform);

    let mut listen_started = FakePlatform::new();
    let mut listen_started_observed = Observed::default();
    let mut connection = listen(
        &mut listen_started,
        &vehicle_address(),
        &mut listen_started_observed,
    )?;
    assert_eq!(listen_started_observed.claim_note_counts, [1]);
    exchange_projection(&mut connection, &mut listen_started);

    let mut dial_started = FakePlatform::new();
    let mut dial_started_observed = Observed::default();
    let mut connection = dial(
        &mut dial_started,
        &vehicle_address(),
        &mut dial_started_observed,
    )?;
    assert_eq!(dial_started_observed.claim_note_counts, [7]);
    exchange_projection(&mut connection, &mut dial_started);
    Ok(())
}
