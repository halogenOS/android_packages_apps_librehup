// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::io;
use std::thread;
use std::time::Duration;

use librehup_aap_bootstrap::{
    BootstrapMessageDetails, Error as BootstrapError, SetupStatus, StartRefusal,
};

use super::{ClaimWhen, PathEnd, PathNote, PathObserver, PathStopped, receive_parameters};
use crate::control::ControlTask;
use crate::{
    BridgeSocket, ConnectError, ControlEvent, ControlFailure, FailureReason, WirelessStage,
    receive_buffer_capacity,
};

const TEST_WAIT: Duration = Duration::from_secs(5);

const VERSION_REQUEST: &[u8] = &[0x08, 0x01, 0x10, 0x00, 0x20, 0xbc, 0x28];
const START: &[u8] = &[
    0x0a, 0x09, b'1', b'9', b'2', b'.', b'0', b'.', b'2', b'.', b'1', 0x10, 0xa8, 0x29,
];
const INFO: &[u8] = &[
    0x0a, 0x07, b't', b'e', b's', b't', b'-', b'a', b'p', 0x12, 0x0b, b'f', b'i', b'x', b't', b'u',
    b'r', b'e', b'-', b'k', b'e', b'y', 0x1a, 0x11, b'0', b'2', b':', b'0', b'0', b':', b'0', b'0',
    b':', b'0', b'0', b':', b'0', b'0', b':', b'0', b'1', 0x20, 0x08, 0x28, 0x01,
];
const WIFI_NOT_STARTED: &[u8] = &[
    0x18, 0xfa, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01,
];
const VEHICLE_WIFI_DISABLED: &[u8] = &[
    0x18, 0xfb, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01,
];

#[derive(Default)]
struct TestObserver {
    stages: Vec<WirelessStage>,
    notes: Vec<PathNote>,
    claims: usize,
    claim_stages: Vec<Option<WirelessStage>>,
}

impl PathObserver for TestObserver {
    fn stage(&mut self, stage: WirelessStage) {
        self.stages.push(stage);
    }

    fn note(&mut self, note: PathNote) {
        self.notes.push(note);
    }

    fn claim(&mut self) -> Result<(), PathStopped> {
        self.claims += 1;
        self.claim_stages.push(self.stages.last().copied());
        Ok(())
    }

    fn stopped(&self) -> bool {
        false
    }
}

fn frame(id: u16, payload: &[u8]) -> io::Result<Vec<u8>> {
    let length = u16::try_from(payload.len())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "frame too long"))?;
    let mut framed = Vec::with_capacity(4 + payload.len());
    framed.extend(length.to_be_bytes());
    framed.extend(id.to_be_bytes());
    framed.extend(payload);
    Ok(framed)
}

fn read_frame(socket: &BridgeSocket) -> io::Result<Option<(u16, Vec<u8>)>> {
    let mut packet = vec![0_u8; 4 + usize::from(u16::MAX)];
    let count = match socket.recv(&mut packet) {
        Ok(0) => return Ok(None),
        Ok(count) => count,
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::UnexpectedEof
                    | io::ErrorKind::ConnectionReset
                    | io::ErrorKind::BrokenPipe
            ) =>
        {
            return Ok(None);
        }
        Err(error) => return Err(error),
    };
    if count < 4 {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "short bootstrap packet on bridge socket",
        ));
    }
    let length = usize::from(u16::from_be_bytes([packet[0], packet[1]]));
    let id = u16::from_be_bytes([packet[2], packet[3]]);
    if count != 4 + length {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("expected single frame of {} bytes, got {count}", 4 + length),
        ));
    }
    Ok(Some((id, packet[4..count].to_vec())))
}

fn start_control(rust: BridgeSocket) -> io::Result<ControlTask> {
    let capacity =
        receive_buffer_capacity(&rust).map_err(|error| io::Error::other(error.to_string()))?;
    ControlTask::start(rust, capacity).map_err(|error| io::Error::other(error.to_string()))
}

fn next_control_event(control: &ControlTask) -> io::Result<ControlEvent> {
    control
        .next_event_timeout(TEST_WAIT)
        .map_err(|error| io::Error::other(error.to_string()))?
        .ok_or_else(|| io::Error::other("timed out waiting for control event"))
}

#[test]
fn vehicle_wifi_start_sends_start_request_once_and_accepts_unprompted_success() -> io::Result<()> {
    let (rust, peer) = BridgeSocket::pair()?;
    let control = start_control(rust)?;
    let mut observed = TestObserver::default();
    let (result, seen) = thread::scope(|scope| -> io::Result<_> {
        let vehicle = scope.spawn(move || -> io::Result<usize> {
            peer.send(&frame(4, VERSION_REQUEST)?)?;
            let mut requests_seen = 0usize;
            while let Some((id, _)) = read_frame(&peer)? {
                if id == 1 {
                    requests_seen += 1;
                    peer.send(&frame(7, &[START, WIFI_NOT_STARTED].concat())?)?;
                    thread::sleep(Duration::from_millis(30));
                    peer.send(&frame(7, START)?)?;
                    peer.send(&frame(3, INFO)?)?;
                }
            }
            Ok(requests_seen)
        });
        let result = receive_parameters::<io::Error>(
            &control,
            TEST_WAIT,
            ClaimWhen::VehicleWifiReady,
            &mut observed,
        );
        drop(control);
        let seen = vehicle
            .join()
            .map_err(|_| io::Error::other("vehicle thread panicked"))??;
        Ok((result, seen))
    })?;

    let parameters = match result {
        Ok(parameters) => parameters,
        Err(error) => return Err(io::Error::other(error.to_string())),
    };
    assert_eq!(parameters.access_point().ssid(), "test-ap");
    assert_eq!(seen, 1);
    assert_eq!(
        observed.stages,
        [WirelessStage::VehicleWifiStart, WirelessStage::WifiDetails]
    );
    assert_eq!(observed.claims, 1);
    assert_eq!(
        observed.claim_stages,
        [Some(WirelessStage::VehicleWifiStart)]
    );
    assert!(
        observed
            .notes
            .contains(&PathNote::StartResponse(SetupStatus::WifiNotStarted))
    );
    Ok(())
}

#[test]
fn vehicle_wifi_start_waits_past_wifi_details_without_spamming_start_requests() -> io::Result<()> {
    let (rust, peer) = BridgeSocket::pair()?;
    let control = start_control(rust)?;
    let mut observed = TestObserver::default();
    let (result, seen) = thread::scope(|scope| -> io::Result<_> {
        let vehicle = scope.spawn(move || -> io::Result<usize> {
            peer.send(&frame(4, VERSION_REQUEST)?)?;
            let mut seen_start_requests = 0usize;
            while let Some((id, _)) = read_frame(&peer)? {
                if id == 1 {
                    seen_start_requests += 1;
                    peer.send(&frame(7, &[START, WIFI_NOT_STARTED].concat())?)?;
                    thread::sleep(Duration::from_millis(60));
                    peer.send(&frame(7, START)?)?;
                    peer.send(&frame(3, INFO)?)?;
                }
            }
            Ok(seen_start_requests)
        });
        let result = receive_parameters::<io::Error>(
            &control,
            Duration::from_millis(25),
            ClaimWhen::VehicleWifiReady,
            &mut observed,
        );
        drop(control);
        let seen = vehicle
            .join()
            .map_err(|_| io::Error::other("vehicle thread panicked"))??;
        Ok((result, seen))
    })?;

    let parameters = match result {
        Ok(parameters) => parameters,
        Err(error) => return Err(io::Error::other(error.to_string())),
    };
    assert_eq!(parameters.access_point().ssid(), "test-ap");
    assert_eq!(seen, 1);
    assert_eq!(
        observed.stages,
        [WirelessStage::VehicleWifiStart, WirelessStage::WifiDetails]
    );
    assert_eq!(observed.claims, 1);
    assert_eq!(
        observed.claim_stages,
        [Some(WirelessStage::VehicleWifiStart)]
    );
    Ok(())
}

#[test]
fn vehicle_wifi_start_closed_by_peer_reports_vehicle_wifi_not_started() -> io::Result<()> {
    let (rust, peer) = BridgeSocket::pair()?;
    let control = start_control(rust)?;
    let mut observed = TestObserver::default();
    let (result, seen) = thread::scope(|scope| -> io::Result<_> {
        let vehicle = scope.spawn(move || -> io::Result<usize> {
            peer.send(&frame(4, VERSION_REQUEST)?)?;
            let not_started = frame(7, &[START, WIFI_NOT_STARTED].concat())?;
            let mut seen_start_requests = 0usize;
            while let Some((id, _)) = read_frame(&peer)? {
                if id == 1 {
                    seen_start_requests += 1;
                    peer.send(&not_started)?;
                    break;
                }
            }
            Ok(seen_start_requests)
        });
        let result = receive_parameters::<io::Error>(
            &control,
            TEST_WAIT,
            ClaimWhen::VehicleWifiReady,
            &mut observed,
        );
        drop(control);
        let seen = vehicle
            .join()
            .map_err(|_| io::Error::other("vehicle thread panicked"))??;
        Ok((result, seen))
    })?;

    let Err(PathEnd::Failed(error)) = result else {
        return Err(io::Error::other(
            "expected vehicle Wi-Fi not started failure",
        ));
    };
    assert!(matches!(
        error,
        ConnectError::Control(ControlFailure::Handshake(
            BootstrapError::ClosedBeforeVehicleWifiStarted
        ))
    ));
    assert_eq!(error.reason(), FailureReason::VehicleWifiNotStarted);
    assert!(!error.reason().needs_person());
    assert_eq!(observed.claims, 0);
    assert_eq!(observed.stages, [WirelessStage::VehicleWifiStart]);
    assert_eq!(seen, 1);
    Ok(())
}

#[test]
fn listen_vehicle_wifi_start_claims_once_and_preserves_wait_across_ping_and_version_request()
-> io::Result<()> {
    let (rust, peer) = BridgeSocket::pair()?;
    let control = start_control(rust)?;
    let mut observed = TestObserver::default();
    let ping = [0x08_u8, 0x2a];
    let (result, counts) = thread::scope(|scope| -> io::Result<_> {
        let vehicle = scope.spawn(move || -> io::Result<(usize, usize, usize, usize)> {
            peer.send(&frame(4, VERSION_REQUEST)?)?;
            let mut start_requests = 0usize;
            let mut version_responses = 0usize;
            let mut ping_replies = 0usize;
            let mut info_requests = 0usize;
            let mut sent_ready = false;
            while let Some((id, payload)) = read_frame(&peer)? {
                match id {
                    1 => {
                        start_requests += 1;
                        if start_requests == 1 {
                            peer.send(&frame(7, &[START, WIFI_NOT_STARTED].concat())?)?;
                            peer.send(&frame(8, &ping)?)?;
                            peer.send(&frame(4, VERSION_REQUEST)?)?;
                        }
                    }
                    2 => {
                        info_requests += 1;
                        peer.send(&frame(3, INFO)?)?;
                    }
                    5 => version_responses += 1,
                    9 => {
                        assert_eq!(payload, ping);
                        ping_replies += 1;
                    }
                    _ => {}
                }
                if !sent_ready && version_responses == 2 && ping_replies == 1 {
                    sent_ready = true;
                    thread::sleep(Duration::from_millis(60));
                    peer.send(&frame(7, START)?)?;
                }
            }
            Ok((
                start_requests,
                version_responses,
                ping_replies,
                info_requests,
            ))
        });
        let result = receive_parameters::<io::Error>(
            &control,
            Duration::from_millis(25),
            ClaimWhen::FirstFrame,
            &mut observed,
        );
        drop(control);
        let counts = vehicle
            .join()
            .map_err(|_| io::Error::other("vehicle thread panicked"))??;
        Ok((result, counts))
    })?;

    let parameters = match result {
        Ok(parameters) => parameters,
        Err(error) => return Err(io::Error::other(error.to_string())),
    };
    assert_eq!(parameters.access_point().ssid(), "test-ap");
    assert_eq!(counts, (1, 2, 1, 1));
    assert_eq!(observed.claims, 1);
    assert_eq!(observed.claim_stages, [None]);
    assert_eq!(
        observed.stages,
        [WirelessStage::VehicleWifiStart, WirelessStage::WifiDetails]
    );
    assert_eq!(
        observed
            .notes
            .iter()
            .filter(|note| matches!(note, PathNote::VehicleWifiStarting))
            .count(),
        1
    );
    Ok(())
}

#[test]
fn a_silent_open_rfcomm_socket_waits_past_wifi_details_until_the_vehicle_speaks() -> io::Result<()>
{
    let (rust, peer) = BridgeSocket::pair()?;
    let control = start_control(rust)?;
    let mut observed = TestObserver::default();
    let result = thread::scope(|scope| -> io::Result<_> {
        let vehicle = scope.spawn(move || -> io::Result<()> {
            thread::sleep(Duration::from_millis(60));
            peer.send(&frame(4, VERSION_REQUEST)?)?;
            while let Some((id, _)) = read_frame(&peer)? {
                if id == 1 {
                    peer.send(&frame(7, START)?)?;
                    peer.send(&frame(3, INFO)?)?;
                }
            }
            Ok(())
        });
        let result = receive_parameters::<io::Error>(
            &control,
            Duration::from_millis(25),
            ClaimWhen::VehicleWifiReady,
            &mut observed,
        );
        drop(control);
        vehicle
            .join()
            .map_err(|_| io::Error::other("vehicle thread panicked"))??;
        Ok(result)
    })?;

    let parameters = match result {
        Ok(parameters) => parameters,
        Err(error) => return Err(io::Error::other(error.to_string())),
    };
    assert_eq!(parameters.access_point().ssid(), "test-ap");
    assert_eq!(observed.claims, 1);
    Ok(())
}

#[test]
fn a_handshake_that_stalls_after_first_frame_times_out_in_wifi_details() -> io::Result<()> {
    let (rust, peer) = BridgeSocket::pair()?;
    let control = start_control(rust)?;
    let mut observed = TestObserver::default();
    peer.send(&frame(4, VERSION_REQUEST)?)?;
    let result = receive_parameters::<io::Error>(
        &control,
        Duration::from_millis(30),
        ClaimWhen::VehicleWifiReady,
        &mut observed,
    );
    drop(control);
    drop(peer);

    let Err(PathEnd::Failed(error)) = result else {
        return Err(io::Error::other("expected bootstrap timeout"));
    };
    assert!(matches!(
        error,
        ConnectError::Control(ControlFailure::BootstrapTimedOut)
    ));
    assert_eq!(error.reason(), FailureReason::ConnectionFailed);
    assert_eq!(observed.claims, 0);
    assert_eq!(observed.stages, []);
    Ok(())
}

#[test]
fn a_silent_rfcomm_socket_closed_by_peer_fails_cleanly() -> io::Result<()> {
    let (rust, peer) = BridgeSocket::pair()?;
    let control = start_control(rust)?;
    let mut observed = TestObserver::default();
    drop(peer);
    let result = receive_parameters::<io::Error>(
        &control,
        TEST_WAIT,
        ClaimWhen::VehicleWifiReady,
        &mut observed,
    );
    drop(control);

    let Err(PathEnd::Failed(error)) = result else {
        return Err(io::Error::other("expected peer closed failure"));
    };
    assert!(matches!(
        error,
        ConnectError::Control(ControlFailure::Handshake(BootstrapError::PeerClosed))
    ));
    assert_eq!(error.reason(), FailureReason::ConnectionFailed);
    assert_eq!(observed.claims, 0);
    Ok(())
}

#[test]
fn a_queued_bootstrap_failure_after_not_started_is_surfaced() -> io::Result<()> {
    let (rust, peer) = BridgeSocket::pair()?;
    let control = start_control(rust)?;
    let mut observed = TestObserver::default();
    let result = thread::scope(|scope| -> io::Result<_> {
        let vehicle = scope.spawn(move || -> io::Result<()> {
            peer.send(&frame(4, VERSION_REQUEST)?)?;
            let mut sent_refusal = false;
            while let Some((id, _)) = read_frame(&peer)? {
                if id == 1 && !sent_refusal {
                    sent_refusal = true;
                    peer.send(&frame(7, &[START, WIFI_NOT_STARTED].concat())?)?;
                    peer.send(&frame(7, &[START, VEHICLE_WIFI_DISABLED].concat())?)?;
                }
            }
            Ok(())
        });
        let result = receive_parameters::<io::Error>(
            &control,
            TEST_WAIT,
            ClaimWhen::VehicleWifiReady,
            &mut observed,
        );
        drop(control);
        vehicle
            .join()
            .map_err(|_| io::Error::other("vehicle thread panicked"))??;
        Ok(result)
    })?;

    let Err(PathEnd::Failed(error)) = result else {
        return Err(io::Error::other("expected bootstrap handshake refusal"));
    };
    assert!(matches!(
        error,
        ConnectError::Control(ControlFailure::Handshake(BootstrapError::StartRefused {
            status: StartRefusal::VehicleWifiDisabled,
        }))
    ));
    assert_eq!(error.reason(), FailureReason::VehicleWifiDisabled);
    assert_eq!(observed.claims, 0);
    Ok(())
}

#[test]
fn same_batch_parameters_precede_post_parameters_failure_and_suppress_post_parameters_sent()
-> io::Result<()> {
    let (rust, peer) = BridgeSocket::pair()?;
    let control = start_control(rust)?;
    let ping = [0x08_u8, 0x2a];
    let mut batch = frame(4, VERSION_REQUEST)?;
    batch.extend_from_slice(&frame(1, START)?);
    batch.extend_from_slice(&frame(3, INFO)?);
    batch.extend_from_slice(&frame(8, &ping)?);
    batch.extend_from_slice(&frame(4, &[])?);
    peer.send(&batch)?;

    let mut received_packets = Vec::new();
    for _ in 0..5 {
        let Some(packet) = read_frame(&peer)? else {
            return Err(io::Error::other("expected 5 discrete outbound frames"));
        };
        received_packets.push(packet);
    }
    assert_eq!(
        received_packets
            .iter()
            .map(|(id, payload)| (*id, payload.len()))
            .collect::<Vec<_>>(),
        [(5, 15), (1, 0), (2, 0), (7, 2), (9, ping.len())]
    );
    assert_eq!(received_packets[4].1, ping);

    drop(peer);
    let mut events = Vec::new();
    for _ in 0..10 {
        events.push(next_control_event(&control)?);
    }
    assert!(matches!(
        &events[0],
        ControlEvent::Received {
            id: 4,
            details: BootstrapMessageDetails::Version { length, version },
        } if *length == VERSION_REQUEST.len() && version.to_string() == "1.0"
    ));
    assert!(matches!(
        &events[1],
        ControlEvent::Sent {
            id: 5,
            payload_len: 15,
        }
    ));
    assert!(matches!(
        &events[2],
        ControlEvent::Sent {
            id: 1,
            payload_len: 0,
        }
    ));
    assert!(matches!(
        &events[3],
        ControlEvent::Received {
            id: 1,
            details: BootstrapMessageDetails::Length(length),
        } if *length == START.len()
    ));
    assert!(matches!(
        &events[4],
        ControlEvent::Sent {
            id: 2,
            payload_len: 0,
        }
    ));
    assert!(matches!(
        &events[5],
        ControlEvent::Sent {
            id: 7,
            payload_len: 2,
        }
    ));
    assert!(matches!(
        &events[6],
        ControlEvent::Received {
            id: 3,
            details: BootstrapMessageDetails::Redacted,
        }
    ));
    assert!(matches!(&events[7], ControlEvent::Parameters(_)));
    assert!(matches!(
        &events[8],
        ControlEvent::MessageFailed(BootstrapError::MalformedMessage { id: 4 })
    ));
    assert!(matches!(&events[9], ControlEvent::Closed));
    Ok(())
}
