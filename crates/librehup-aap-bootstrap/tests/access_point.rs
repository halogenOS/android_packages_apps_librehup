// SPDX-License-Identifier: GPL-3.0-only
use librehup_aap_bootstrap::{Bootstrap, BootstrapParameters, Error, Event};

const START: &[u8] = &[
    0x0a, 0x09, b'1', b'9', b'2', b'.', b'0', b'.', b'2', b'.', b'1', 0x10, 0xa8, 0x29,
];
const INFO: &[u8] = &[
    0x0a, 0x07, b't', b'e', b's', b't', b'-', b'a', b'p', 0x12, 0x0b, b'f', b'i', b'x', b't', b'u',
    b'r', b'e', b'-', b'k', b'e', b'y', 0x1a, 0x11, b'0', b'2', b':', b'0', b'0', b':', b'0', b'0',
    b':', b'0', b'0', b':', b'0', b'0', b':', b'0', b'1', 0x20, 0x08, 0x28, 0x01,
];

fn frame(id: u16, payload: &[u8]) -> Vec<u8> {
    let Ok(length) = u16::try_from(payload.len()) else {
        panic!("test frame is too long");
    };
    let mut framed = Vec::new();
    framed.extend(length.to_be_bytes());
    framed.extend(id.to_be_bytes());
    framed.extend(payload);
    framed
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
            .filter(|event| !matches!(event, Event::Received { .. }))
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

#[test]
fn bssid_is_optional_but_must_be_a_valid_mac_address() {
    let Some(field) = INFO.windows(2).position(|bytes| bytes == [0x1a, 0x11]) else {
        panic!("BSSID field missing from fixture");
    };
    let mut without_bssid = INFO.to_vec();
    drop(without_bssid.drain(field..field + 19));
    let mut session = Bootstrap::new();
    let mut input = frame(1, START);
    input.extend_from_slice(&frame(3, &without_bssid));
    let parameters = one_parameters(&receive(&mut session, &input));
    assert_eq!(parameters.access_point().bssid(), None);

    let malformed = INFO
        .iter()
        .map(|byte| if *byte == b'0' { b'g' } else { *byte })
        .collect::<Vec<_>>();
    let mut input = frame(1, START);
    input.extend_from_slice(&frame(3, &malformed));
    let mut session = Bootstrap::new();
    assert_eq!(
        receive_all(&mut session, &input),
        Err(Error::MalformedMessage { id: 3 })
    );
}

#[test]
fn information_before_endpoint_is_not_requested_again() {
    let mut session = Bootstrap::new();
    assert_eq!(receive(&mut session, &frame(3, INFO)), Vec::new());
    assert_eq!(session.take_frames(), Vec::new());
    let parameters = one_parameters(&receive(&mut session, &frame(1, START)));
    assert_eq!(parameters.access_point().ssid(), "test-ap");
    let frames = session.take_frames();
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].bytes(), frame(7, &[0x18, 0x00]));
}
