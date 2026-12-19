// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;

use librehup_aap_bootstrap::{
    Bootstrap, BootstrapMessageDetails, BootstrapParameters, ConnectStatus, Error, Event,
    Frequency, MacAddress, SecurityMode, SetupStatus, StartRefusal,
};

const SERIAL_FIELD: &[u8] = &[0x1a, 0x07, b'u', b'n', b'k', b'n', b'o', b'w', b'n'];
const START: &[u8] = &[
    0x0a, 0x09, b'1', b'9', b'2', b'.', b'0', b'.', b'2', b'.', b'1', 0x10, 0xa8, 0x29,
];
const INFO: &[u8] = &[
    0x0a, 0x07, b't', b'e', b's', b't', b'-', b'a', b'p', 0x12, 0x0b, b'f', b'i', b'x', b't', b'u',
    b'r', b'e', b'-', b'k', b'e', b'y', 0x1a, 0x11, b'0', b'2', b':', b'0', b'0', b':', b'0', b'0',
    b':', b'0', b'0', b':', b'0', b'0', b':', b'0', b'1', 0x20, 0x08, 0x28, 0x01,
];
const REFUSED_VERSION_STATUS: &[u8] = &[
    0x20, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01,
];

fn frame(id: u16, payload: &[u8]) -> Vec<u8> {
    let Ok(length) = u16::try_from(payload.len()) else {
        panic!("test frame is too long");
    };
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&length.to_be_bytes());
    bytes.extend_from_slice(&id.to_be_bytes());
    bytes.extend_from_slice(payload);
    bytes
}

fn receive_all(session: &mut Bootstrap, bytes: &[u8]) -> Result<Vec<Event>, Error> {
    session.push(bytes)?;
    let mut events = Vec::new();
    while let Some(frame_events) = session.next_events()? {
        events.extend(frame_events);
    }
    Ok(events)
}

fn receive(session: &mut Bootstrap, bytes: &[u8]) -> Vec<Event> {
    match receive_all(session, bytes) {
        Ok(events) => events
            .into_iter()
            .filter(|event| !matches!(event, Event::Received { .. } | Event::StartResponse(_)))
            .collect(),
        Err(error) => panic!("unexpected bootstrap error: {error}"),
    }
}

fn one_parameters(events: &[Event]) -> BootstrapParameters {
    match events {
        [Event::Parameters(parameters)] => parameters.clone(),
        _ => panic!("expected exactly one parameters event, got {events:?}"),
    }
}

fn take_output(session: &mut Bootstrap) -> Vec<u8> {
    session
        .take_frames()
        .into_iter()
        .flat_map(|frame| frame.bytes().to_vec())
        .collect()
}

fn complete_with_start(session: &mut Bootstrap) -> (BootstrapParameters, Vec<u8>) {
    let mut input = frame(1, START);
    input.extend_from_slice(&frame(3, INFO));
    let events = receive(session, &input);
    let parameters = one_parameters(&events);
    (parameters, take_output(session))
}

fn version_request(major: u8, minor: u8) -> Vec<u8> {
    frame(4, &[0x08, major, 0x10, minor])
}

fn version_response(major: u8, minor: u8, status: &[u8]) -> Vec<u8> {
    let mut payload = vec![0x08, major, 0x10, minor];
    payload.extend_from_slice(SERIAL_FIELD);
    payload.extend_from_slice(status);
    frame(5, &payload)
}

fn accepted_version(major: u8, minor: u8) -> Vec<u8> {
    version_response(major, minor, &[0x20, 0x00])
}

fn start_response(status: &[u8]) -> Vec<u8> {
    let mut payload = START.to_vec();
    payload.extend_from_slice(status);
    payload
}

fn information_with_modes(security: u8, access_point_type: u8) -> Vec<u8> {
    let mut information = INFO.to_vec();
    information.truncate(INFO.len() - 4);
    information.extend_from_slice(&[0x20, security, 0x28, access_point_type]);
    information
}

#[test]
fn frames_survive_coalescing_and_every_single_byte_split() {
    let ping = [0x08, 0xac, 0x02];
    let mut input = frame(8, &ping);
    input.extend_from_slice(&frame(9, &[]));

    let mut coalesced = Bootstrap::new();
    assert_eq!(receive(&mut coalesced, &input), Vec::new());
    assert_eq!(take_output(&mut coalesced), frame(9, &ping));

    let mut split = Bootstrap::new();
    for byte in &input {
        assert_eq!(receive(&mut split, &[*byte]), Vec::new());
    }
    assert_eq!(take_output(&mut split), frame(9, &ping));
}

#[test]
fn truncated_header_and_payload_are_typed_errors() {
    for bytes in [
        &[0x00, 0x02, 0x00][..],
        &[0x00, 0x04, 0x00, 0x03, 0x0a, 0x05][..],
    ] {
        let mut session = Bootstrap::new();
        assert_eq!(receive(&mut session, bytes), Vec::new());
        assert_eq!(
            session.close(),
            Err(Error::TruncatedFrame {
                remaining: bytes.len(),
            })
        );
    }
}

#[test]
fn every_legacy_accepted_major_reaches_the_same_typed_parameters() {
    for major in [0, 1, 4, 5, 6] {
        let mut session = Bootstrap::new();
        assert_eq!(
            receive(&mut session, &version_request(major, 0)),
            Vec::new()
        );
        let mut expected = accepted_version(major, 0);
        expected.extend_from_slice(&frame(1, &[]));
        assert_eq!(take_output(&mut session), expected);

        let (parameters, output) = complete_with_start(&mut session);
        let mut expected = frame(2, &[]);
        expected.extend_from_slice(&frame(7, &[0x18, 0x00]));
        assert_eq!(output, expected);
        assert_eq!(parameters.endpoint().address(), "192.0.2.1");
        assert_eq!(parameters.endpoint().port(), 5288);
        assert_eq!(parameters.access_point().ssid(), "test-ap");
        assert_eq!(
            parameters.access_point().passphrase().as_str(),
            "fixture-key"
        );
        let bssid = parameters.access_point().bssid();
        assert_eq!(bssid.map(MacAddress::as_str), Some("02:00:00:00:00:01"));
        assert_eq!(
            parameters.access_point().security(),
            SecurityMode::Wpa2Personal
        );
        assert_eq!(parameters.announced_frequency(), None);
    }
}

#[test]
fn version_request_requires_both_version_fields() {
    for payload in [&[][..], &[0x08, 0x01][..], &[0x10, 0x00][..]] {
        let mut session = Bootstrap::new();
        assert_eq!(
            receive_all(&mut session, &frame(4, payload)),
            Err(Error::MalformedMessage { id: 4 })
        );
        assert_eq!(take_output(&mut session), Vec::new());
    }
}

#[test]
fn rejected_major_sends_refusal_then_fails() {
    let mut session = Bootstrap::new();
    assert_eq!(
        receive_all(&mut session, &version_request(2, 0)),
        Err(Error::UnsupportedVersion { major: 2, minor: 0 })
    );
    assert_eq!(
        take_output(&mut session),
        version_response(2, 0, REFUSED_VERSION_STATUS)
    );
    assert_eq!(receive_all(&mut session, &[]), Err(Error::HandshakeFailed));
}

#[test]
fn connect_status_depends_on_the_negotiated_version() {
    for (major, minor, expected) in [
        (0, 0, true),
        (1, 7, true),
        (4, 4, true),
        (4, 5, false),
        (5, 0, false),
        (6, 2, false),
    ] {
        let mut session = Bootstrap::new();
        assert_eq!(
            receive(&mut session, &version_request(major, minor)),
            Vec::new()
        );
        drop(session.take_frames());
        drop(complete_with_start(&mut session));
        assert_eq!(
            session.report_connect_status(ConnectStatus::Success),
            Ok(())
        );
        let expected_output = if expected {
            frame(6, &[0x08, 0x00])
        } else {
            Vec::new()
        };
        assert_eq!(take_output(&mut session), expected_output);
    }
}

#[test]
fn connect_status_without_a_version_is_sent_only_after_endpoint_and_only_once() {
    let mut session = Bootstrap::new();
    assert_eq!(
        session.report_connect_status(ConnectStatus::Success),
        Ok(())
    );
    assert_eq!(take_output(&mut session), Vec::new());
    drop(complete_with_start(&mut session));
    for _ in 0..2 {
        assert_eq!(
            session.report_connect_status(ConnectStatus::Success),
            Ok(())
        );
    }
    assert_eq!(take_output(&mut session), frame(6, &[0x08, 0x00]));
}

#[test]
fn connect_status_failure_uses_the_observed_negative_int32_encoding() {
    let mut session = Bootstrap::new();
    drop(complete_with_start(&mut session));
    assert_eq!(
        session.report_connect_status(ConnectStatus::WifiNetworkUnavailable),
        Ok(())
    );
    assert_eq!(
        take_output(&mut session),
        frame(
            6,
            &[
                0x08, 0xf5, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01
            ]
        )
    );
}

#[test]
fn connect_status_can_follow_a_setup_failure_with_an_endpoint() {
    let mut session = Bootstrap::new();
    assert_eq!(receive(&mut session, &frame(1, START)), Vec::new());
    drop(session.take_frames());
    assert_eq!(
        receive_all(&mut session, &frame(3, &information_with_modes(99, 1))),
        Err(Error::UnsupportedSetup)
    );
    for _ in 0..2 {
        assert_eq!(
            session.report_connect_status(ConnectStatus::WifiIncorrectCredentials),
            Ok(())
        );
    }
    assert_eq!(
        take_output(&mut session),
        frame(
            6,
            &[
                0x08, 0xfd, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01
            ]
        )
    );
}

#[test]
fn start_refusal_has_a_typed_reason() {
    for (wire_status, expected) in [
        (
            &[
                0x18, 0xf9, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01,
            ][..],
            StartRefusal::InvalidHost,
        ),
        (
            &[
                0x18, 0xfd, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01,
            ][..],
            StartRefusal::WifiIncorrectCredentials,
        ),
        (
            &[
                0x18, 0xfc, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01,
            ][..],
            StartRefusal::ProjectionAlreadyStarted,
        ),
        (
            &[
                0x18, 0xf4, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01,
            ][..],
            StartRefusal::Unknown(-12),
        ),
        (
            &[
                0x18, 0xfb, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01,
            ][..],
            StartRefusal::VehicleWifiDisabled,
        ),
        (
            &[
                0x18, 0xf5, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01,
            ][..],
            StartRefusal::VehicleWifiNetworkUnavailable,
        ),
        (&[0x18, 0x07][..], StartRefusal::Unknown(7)),
    ] {
        let mut session = Bootstrap::new();
        assert_eq!(receive(&mut session, &version_request(1, 0)), Vec::new());
        drop(session.take_frames());
        match receive_all(&mut session, &frame(7, &start_response(wire_status))) {
            Err(Error::StartRefused { status }) => assert_eq!(status, expected),
            result => panic!("expected typed start refusal, got {result:?}"),
        }
        assert_eq!(
            receive_all(&mut session, &frame(7, START)),
            Err(Error::HandshakeFailed)
        );
    }
}

#[test]
fn every_setup_message_is_reported_by_its_id_before_what_it_caused() {
    let mut session = Bootstrap::new();
    let mut input = version_request(1, 0);
    input.extend_from_slice(&frame(8, &[0x08, 0x2a]));
    input.extend_from_slice(&frame(1, START));
    input.extend_from_slice(&frame(3, INFO));
    let Ok(events) = receive_all(&mut session, &input) else {
        panic!("the setup is refused");
    };

    let received: Vec<(u16, Option<usize>, Option<String>)> = events
        .iter()
        .filter_map(|event| match event {
            Event::Received { id, details } => match details {
                BootstrapMessageDetails::Version { length, version } => {
                    Some((*id, Some(*length), Some(version.to_string())))
                }
                BootstrapMessageDetails::Length(length) => Some((*id, Some(*length), None)),
                BootstrapMessageDetails::Redacted => Some((*id, None, None)),
            },
            _ => None,
        })
        .collect();
    assert_eq!(
        received,
        [
            (4, Some(4), Some("1.0".to_owned())),
            (8, Some(2), None),
            (1, Some(START.len()), None),
            (3, None, None),
        ]
    );
    assert!(matches!(
        events.as_slice(),
        [
            ..,
            Event::Received {
                id: 3,
                details: BootstrapMessageDetails::Redacted,
            },
            Event::Parameters(_)
        ]
    ));
    assert_eq!(
        receive_all(&mut session, &frame(8, &[0x08, 0x2a])),
        Ok(Vec::new())
    );
}

#[test]
fn outbound_replies_preserve_individual_frame_boundaries() {
    let mut session = Bootstrap::new();
    assert_eq!(receive(&mut session, &version_request(4, 3)), Vec::new());
    let version_reply = session.take_frames();
    assert_eq!(version_reply.len(), 2);
    assert_eq!(version_reply[0].id(), 5);
    assert_eq!(
        version_reply[0].payload_len(),
        accepted_version(4, 3).len() - 4
    );
    assert!(version_reply[0].is_handshake());
    assert_eq!(version_reply[0].bytes(), accepted_version(4, 3));
    assert_eq!(version_reply[1].id(), 1);
    assert_eq!(version_reply[1].payload_len(), 0);
    assert!(version_reply[1].is_handshake());
    assert_eq!(version_reply[1].bytes(), frame(1, &[]));
    assert_eq!(session.take_frames(), Vec::new());

    assert_eq!(receive(&mut session, &frame(1, START)), Vec::new());
    let start_reply = session.take_frames();
    assert_eq!(start_reply.len(), 2);
    assert_eq!(start_reply[0].id(), 2);
    assert_eq!(start_reply[0].payload_len(), 0);
    assert!(start_reply[0].is_handshake());
    assert_eq!(start_reply[0].bytes(), frame(2, &[]));
    assert_eq!(start_reply[1].id(), 7);
    assert_eq!(start_reply[1].payload_len(), 2);
    assert!(start_reply[1].is_handshake());
    assert_eq!(start_reply[1].bytes(), frame(7, &[0x18, 0x00]));
    assert_eq!(session.take_frames(), Vec::new());

    drop(one_parameters(&receive(&mut session, &frame(3, INFO))));
    assert_eq!(receive(&mut session, &frame(8, &[0x08, 0x2a])), Vec::new());
    let post_ping = session.take_frames();
    assert_eq!(post_ping.len(), 1);
    assert!(!post_ping[0].is_handshake());
    assert_eq!(
        session.report_connect_status(ConnectStatus::Success),
        Ok(())
    );
    let status_frame = session.take_frames();
    assert_eq!(status_frame.len(), 1);
    assert!(!status_frame[0].is_handshake());
}

#[test]
fn successful_start_response_without_status_supplies_endpoint() {
    let mut session = Bootstrap::new();
    assert_eq!(receive(&mut session, &version_request(1, 0)), Vec::new());
    drop(session.take_frames());
    assert_eq!(receive(&mut session, &frame(7, START)), Vec::new());
    assert_eq!(take_output(&mut session), frame(2, &[]));
    let parameters = one_parameters(&receive(&mut session, &frame(3, INFO)));
    assert_eq!(parameters.endpoint().port(), 5288);
}

#[test]
fn wifi_not_started_reports_the_vehicle_wifi_start_until_a_later_successful_start_response() {
    let mut session = Bootstrap::new();
    assert_eq!(receive(&mut session, &version_request(1, 0)), Vec::new());
    drop(session.take_frames());
    let waiting = start_response(&[
        0x18, 0xfa, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01,
    ]);
    assert_eq!(
        receive(&mut session, &frame(7, &waiting)),
        [Event::VehicleWifiStarting]
    );
    assert_eq!(take_output(&mut session), Vec::new());
    assert_eq!(
        receive(&mut session, &frame(7, &start_response(&[0x18, 0x00]))),
        [Event::VehicleWifiStarted]
    );
    assert_eq!(take_output(&mut session), frame(2, &[]));
    assert_eq!(take_output(&mut session), Vec::new());
}

#[test]
fn start_response_reports_decoded_setup_status() {
    let mut session = Bootstrap::new();
    assert_eq!(receive(&mut session, &version_request(1, 0)), Vec::new());
    drop(session.take_frames());

    let waiting = start_response(&[
        0x18, 0xfa, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01,
    ]);
    assert_eq!(
        receive_all(&mut session, &frame(7, &waiting)),
        Ok(vec![
            Event::StartResponse(SetupStatus::WifiNotStarted),
            Event::VehicleWifiStarting,
        ])
    );
    assert_eq!(
        SetupStatus::WifiNotStarted.to_string(),
        "WifiNotStarted (-6)"
    );
    assert_eq!(
        SetupStatus::ProjectionAlreadyStarted.to_string(),
        "ProjectionAlreadyStarted (-4)"
    );
    assert_eq!(SetupStatus::Success.to_string(), "Success");
    assert_eq!(SetupStatus::Unknown(99).to_string(), "Unknown (99)");

    assert_eq!(
        receive_all(&mut session, &frame(7, &start_response(&[0x18, 0x00]))),
        Ok(vec![
            Event::StartResponse(SetupStatus::Success),
            Event::VehicleWifiStarted,
        ])
    );
}

#[test]
fn repeated_version_request_before_endpoint_resends_start_request() {
    let mut session = Bootstrap::new();
    assert_eq!(receive(&mut session, &version_request(1, 0)), Vec::new());
    let mut expected = accepted_version(1, 0);
    expected.extend_from_slice(&frame(1, &[]));
    assert_eq!(take_output(&mut session), expected);

    assert_eq!(receive(&mut session, &version_request(1, 0)), Vec::new());
    assert_eq!(take_output(&mut session), expected);

    assert_eq!(receive(&mut session, &frame(7, START)), Vec::new());
    assert_eq!(take_output(&mut session), frame(2, &[]));
    assert_eq!(receive(&mut session, &version_request(1, 0)), Vec::new());
    assert_eq!(take_output(&mut session), accepted_version(1, 0));
}

#[test]
fn repeated_version_request_during_vehicle_wifi_start_preserves_phase() {
    let mut session = Bootstrap::new();
    assert_eq!(receive(&mut session, &version_request(1, 0)), Vec::new());
    let mut initial = accepted_version(1, 0);
    initial.extend_from_slice(&frame(1, &[]));
    assert_eq!(take_output(&mut session), initial);

    let waiting = start_response(&[
        0x18, 0xfa, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01,
    ]);
    assert_eq!(
        receive(&mut session, &frame(7, &waiting)),
        [Event::VehicleWifiStarting]
    );

    assert_eq!(receive(&mut session, &version_request(1, 0)), Vec::new());
    assert_eq!(take_output(&mut session), accepted_version(1, 0));

    assert_eq!(
        receive(&mut session, &frame(7, START)),
        [Event::VehicleWifiStarted]
    );
    assert_eq!(take_output(&mut session), frame(2, &[]));
}

#[test]
fn version_announcement_supplies_scalar_frequency_and_ignores_a_record() {
    for (extra_fields, expected) in [
        (&[0x20, 0xbc, 0x28][..], Some(5180)),
        (&[0x22, 0x02, 0x08, 0x01][..], None),
    ] {
        let mut payload = vec![0x08, 0x01, 0x10, 0x00];
        payload.extend_from_slice(extra_fields);
        let mut session = Bootstrap::new();
        assert_eq!(receive(&mut session, &frame(4, &payload)), Vec::new());
        drop(session.take_frames());
        let (parameters, _) = complete_with_start(&mut session);
        assert_eq!(
            parameters.announced_frequency().map(Frequency::megahertz),
            expected
        );
    }
}

#[test]
fn ping_is_answered_after_parameters_and_rfcomm_close_is_an_event() {
    let mut session = Bootstrap::new();
    drop(complete_with_start(&mut session));
    assert_eq!(receive(&mut session, &frame(8, &[0x08, 0x2a])), Vec::new());
    assert_eq!(take_output(&mut session), frame(9, &[0x08, 0x2a]));
    assert_eq!(session.close(), Ok(vec![Event::LinkClosed]));
    assert_eq!(receive_all(&mut session, &[]), Err(Error::LinkClosed));
    assert_eq!(
        session.report_connect_status(ConnectStatus::Success),
        Err(Error::LinkClosed)
    );
    assert_eq!(take_output(&mut session), Vec::new());
}

#[test]
fn malformed_control_message_is_recoverable_after_parameters() {
    let mut session = Bootstrap::new();
    drop(complete_with_start(&mut session));
    let events = receive(&mut session, &frame(3, &[0x0a]));
    assert!(matches!(
        events.as_slice(),
        [Event::ControlMessageFailed(Error::MessageDecodeFailed {
            id: 3,
            ..
        })]
    ));
    assert_eq!(receive(&mut session, &frame(8, &[0x08, 0x2a])), Vec::new());
    assert_eq!(take_output(&mut session), frame(9, &[0x08, 0x2a]));
    assert_eq!(session.close(), Ok(vec![Event::LinkClosed]));
}

#[test]
fn parameters_survive_a_later_bad_frame_in_the_same_chunk() {
    let mut setup = frame(1, START);
    setup.extend_from_slice(&frame(3, INFO));
    let malformed = frame(4, &[]);
    let mut coalesced_input = setup.clone();
    coalesced_input.extend_from_slice(&malformed);

    let mut coalesced = Bootstrap::new();
    let coalesced_events = receive(&mut coalesced, &coalesced_input);
    let coalesced_output = take_output(&mut coalesced);
    let mut split = Bootstrap::new();
    let mut split_events = receive(&mut split, &setup);
    split_events.extend(receive(&mut split, &malformed));

    assert_eq!(coalesced_events, split_events);
    assert_eq!(coalesced_output, take_output(&mut split));
    assert!(matches!(
        coalesced_events.as_slice(),
        [
            Event::Parameters(_),
            Event::ControlMessageFailed(Error::MalformedMessage { id: 4 })
        ]
    ));
}

#[test]
fn close_before_parameters_is_a_typed_failure() {
    let mut session = Bootstrap::new();
    assert_eq!(session.close(), Err(Error::PeerClosed));
}

#[test]
fn close_during_vehicle_wifi_start_reports_closed_before_vehicle_wifi_started() {
    let mut session = Bootstrap::new();
    assert_eq!(receive(&mut session, &version_request(1, 0)), Vec::new());
    let mut initial = accepted_version(1, 0);
    initial.extend_from_slice(&frame(1, &[]));
    assert_eq!(take_output(&mut session), initial);
    let waiting = start_response(&[
        0x18, 0xfa, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01,
    ]);
    assert_eq!(
        receive(&mut session, &frame(7, &waiting)),
        [Event::VehicleWifiStarting]
    );
    assert_eq!(take_output(&mut session), Vec::new());

    let error = match session.close() {
        Err(error) => error,
        Ok(events) => panic!("expected vehicle Wi-Fi close failure, got {events:?}"),
    };
    assert_eq!(error, Error::ClosedBeforeVehicleWifiStarted);
    assert_eq!(
        error.to_string(),
        "receiver closed while its Wi-Fi had not started"
    );
    assert!(StdError::source(&error).is_none());
    assert_eq!(session.close(), Err(Error::HandshakeFailed));
}

#[test]
fn close_in_start_and_information_phases_still_reports_peer_closed() {
    let mut initial = accepted_version(1, 0);
    initial.extend_from_slice(&frame(1, &[]));

    let mut start_phase = Bootstrap::new();
    assert_eq!(
        receive(&mut start_phase, &version_request(1, 0)),
        Vec::new()
    );
    assert_eq!(take_output(&mut start_phase), initial);
    assert_eq!(start_phase.close(), Err(Error::PeerClosed));

    let mut information_phase = Bootstrap::new();
    assert_eq!(
        receive(&mut information_phase, &version_request(1, 0)),
        Vec::new()
    );
    assert_eq!(take_output(&mut information_phase), initial);
    assert_eq!(
        receive(&mut information_phase, &frame(7, START)),
        Vec::new()
    );
    assert_eq!(take_output(&mut information_phase), frame(2, &[]));
    assert_eq!(information_phase.close(), Err(Error::PeerClosed));

    let waiting = start_response(&[
        0x18, 0xfa, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01,
    ]);
    let mut after_vehicle_wifi_start = Bootstrap::new();
    assert_eq!(
        receive(&mut after_vehicle_wifi_start, &version_request(1, 0)),
        Vec::new()
    );
    assert_eq!(take_output(&mut after_vehicle_wifi_start), initial);
    assert_eq!(
        receive(&mut after_vehicle_wifi_start, &frame(7, &waiting)),
        [Event::VehicleWifiStarting]
    );
    assert_eq!(take_output(&mut after_vehicle_wifi_start), Vec::new());
    assert_eq!(
        receive(
            &mut after_vehicle_wifi_start,
            &frame(7, &start_response(&[0x18, 0x00]))
        ),
        [Event::VehicleWifiStarted]
    );
    assert_eq!(take_output(&mut after_vehicle_wifi_start), frame(2, &[]));
    assert_eq!(after_vehicle_wifi_start.close(), Err(Error::PeerClosed));
}

#[test]
fn truncated_frame_during_vehicle_wifi_start_reports_truncated_frame() {
    let mut session = Bootstrap::new();
    assert_eq!(receive(&mut session, &version_request(1, 0)), Vec::new());
    let mut initial = accepted_version(1, 0);
    initial.extend_from_slice(&frame(1, &[]));
    assert_eq!(take_output(&mut session), initial);
    let waiting = start_response(&[
        0x18, 0xfa, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01,
    ]);
    assert_eq!(
        receive(&mut session, &frame(7, &waiting)),
        [Event::VehicleWifiStarting]
    );
    assert_eq!(take_output(&mut session), Vec::new());

    let partial = [0x00, 0x04, 0x00, 0x07, 0x0a];
    assert_eq!(receive(&mut session, &partial), Vec::new());
    assert_eq!(
        session.close(),
        Err(Error::TruncatedFrame {
            remaining: partial.len(),
        })
    );
}

#[test]
fn unsupported_access_point_modes_never_produce_parameters() {
    for information in [information_with_modes(99, 1), information_with_modes(8, 2)] {
        let mut session = Bootstrap::new();
        assert_eq!(receive(&mut session, &frame(1, START)), Vec::new());
        drop(session.take_frames());
        assert_eq!(
            receive_all(&mut session, &frame(3, &information)),
            Err(Error::UnsupportedSetup)
        );
        assert_eq!(
            receive_all(&mut session, &frame(8, &[])),
            Err(Error::HandshakeFailed)
        );
    }
}

#[test]
fn absent_access_point_type_is_accepted_without_becoming_public_output() {
    let mut session = Bootstrap::new();
    assert_eq!(receive(&mut session, &frame(1, START)), Vec::new());
    drop(session.take_frames());
    let parameters = one_parameters(&receive(&mut session, &frame(3, &INFO[..INFO.len() - 2])));
    assert_eq!(parameters.access_point().ssid(), "test-ap");
}

#[test]
fn transition_security_and_static_access_point_type_are_accepted() {
    let mut session = Bootstrap::new();
    assert_eq!(receive(&mut session, &frame(1, START)), Vec::new());
    drop(session.take_frames());
    let parameters = one_parameters(&receive(
        &mut session,
        &frame(3, &information_with_modes(12, 0)),
    ));
    assert_eq!(
        parameters.access_point().security(),
        SecurityMode::WpaWpa2Personal
    );
}

#[test]
fn access_point_values_are_redacted_from_formatted_values_and_errors() {
    let mut session = Bootstrap::new();
    let (parameters, _) = complete_with_start(&mut session);
    let event = Event::Parameters(parameters.clone());
    let access_point = parameters.access_point();
    let formatted = format!("{} {access_point:?} {event:?}", access_point.passphrase());
    for private_value in ["test-ap", "fixture-key", "02:00:00:00:00:01"] {
        assert!(!formatted.contains(private_value));
    }

    let short_secret = [
        0x0a, 0x07, b't', b'e', b's', b't', b'-', b'a', b'p', 0x12, 0x07, b's', b'e', b'c', b'r',
        b'e', b't', b'7', 0x1a, 0x11, b'0', b'2', b':', b'0', b'0', b':', b'0', b'0', b':', b'0',
        b'0', b':', b'0', b'0', b':', b'0', b'1', 0x20, 0x08, 0x28, 0x01,
    ];
    let mut rejected = Bootstrap::new();
    assert_eq!(receive(&mut rejected, &frame(1, START)), Vec::new());
    let error = match receive_all(&mut rejected, &frame(3, &short_secret)) {
        Err(error) => error,
        Ok(events) => panic!("short passphrase was accepted: {events:?}"),
    };
    assert_eq!(error, Error::MalformedMessage { id: 3 });
    let formatted = format!("{error:?} {error}");
    for private_value in ["test-ap", "secret7", "02:00:00:00:00:01"] {
        assert!(!formatted.contains(private_value));
    }
}

#[test]
fn decode_failure_has_a_typed_source_without_access_point_values() {
    let mut session = Bootstrap::new();
    let error = match receive_all(&mut session, &frame(3, &INFO[..INFO.len() - 1])) {
        Err(error @ Error::MessageDecodeFailed { id: 3, .. }) => error,
        result => panic!("expected a decode failure, got {result:?}"),
    };
    let mut sources = Vec::new();
    let mut source = StdError::source(&error);
    while let Some(cause) = source {
        sources.push(format!("{cause} {cause:?}"));
        source = cause.source();
    }
    assert_ne!(sources, Vec::<String>::new());
    let formatted = format!("{error:?} {error} {}", sources.join(" "));
    for private_value in ["test-ap", "fixture-key", "02:00:00:00:00:01"] {
        assert!(!formatted.contains(private_value));
    }
}
