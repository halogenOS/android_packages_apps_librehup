// SPDX-License-Identifier: GPL-3.0-only
use librehup_aap_input::{
    DisabledReason, Event, GeometryError, Key, KeyEvent, Rectangle, Size, VideoGeometry,
};
use librehup_aap_protocol::{Outbox, Service};

use super::support::{
    Harness, INPUT_REPORT, KEY_BINDING_RESPONSE, input_report, key_event, status,
};

#[test]
fn opening_requests_exactly_the_advertised_keycodes() {
    let mut harness = Harness::new(&[3, 4, 84, 65_537]);
    let messages = harness.opened();
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].channel(), 7);
    assert_eq!(messages[0].id(), 0x8002);
    assert!(messages[0].is_encrypted());
    assert!(!messages[0].is_control());
    assert_eq!(
        messages[0].body(),
        [0x0a, 0x06, 0x03, 0x04, 0x54, 0x81, 0x80, 0x04]
    );
}

#[test]
fn an_empty_advertised_key_list_produces_an_empty_request() {
    let mut harness = Harness::new(&[]);
    let messages = harness.opened();
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].body(), []);
}

#[test]
fn a_successful_binding_makes_input_ready() {
    let mut harness = Harness::new(&[4]);
    drop(harness.opened());
    assert_eq!(
        harness.receive(KEY_BINDING_RESPONSE, &status(Some(0))),
        [Event::Ready]
    );
}

#[test]
fn a_refused_open_disables_only_input() {
    let mut harness = Harness::new(&[4]);
    let mut out = Outbox::new(harness.channel);
    harness.input.refused(&mut out);
    let (messages, events) = out.into_parts();
    assert_eq!(messages, []);
    assert_eq!(events, [Event::Disabled(DisabledReason::OpenRefused)]);
}

#[test]
fn refused_missing_and_malformed_bindings_disable_only_input() {
    for (body, reason) in [
        (status(Some(1)), DisabledReason::KeyBindingRefused),
        (status(None), DisabledReason::KeyBindingRefused),
        (vec![0xff], DisabledReason::MalformedKeyBinding),
    ] {
        let mut harness = Harness::new(&[4]);
        drop(harness.opened());
        assert_eq!(
            harness.receive(KEY_BINDING_RESPONSE, &body),
            [Event::Disabled(reason)]
        );
        assert_eq!(harness.touch(None, None, &[(7, 10, 10)]), []);
    }
}

#[test]
fn keys_are_reported_before_and_after_binding() {
    let mut harness = Harness::new(&[4]);
    drop(harness.opened());
    let key = key_event(&[(4, true, Some(false))]);
    let report = input_report(1, None, Some(&key));
    let unbound = KeyEvent {
        key: Key::Back,
        down: true,
        long_press: Some(false),
        bound: false,
    };
    assert_eq!(
        harness.receive(INPUT_REPORT, &report),
        [Event::Key(unbound)]
    );
    assert_eq!(
        harness.receive(KEY_BINDING_RESPONSE, &status(Some(0))),
        [Event::Ready]
    );
    let bound = KeyEvent {
        bound: true,
        ..unbound
    };
    assert_eq!(harness.receive(INPUT_REPORT, &report), [Event::Key(bound)]);
}

#[test]
fn malformed_reports_before_readiness_are_ignored() {
    let mut harness = Harness::new(&[]);
    drop(harness.opened());
    assert_eq!(harness.receive(INPUT_REPORT, &[0xff]), []);
}

#[test]
fn geometry_must_be_nonempty_and_inside_the_frame() {
    let frame = Size {
        width: 800,
        height: 480,
    };
    let shown = Rectangle {
        left: 0,
        top: 0,
        width: 800,
        height: 480,
    };
    assert_eq!(
        VideoGeometry::new(Size { width: 0, ..frame }, shown),
        Err(GeometryError::EmptyFrame)
    );
    assert_eq!(
        VideoGeometry::new(frame, Rectangle { width: 0, ..shown }),
        Err(GeometryError::EmptyShownArea)
    );
    assert_eq!(
        VideoGeometry::new(frame, Rectangle { left: 1, ..shown }),
        Err(GeometryError::ShownAreaOutsideFrame)
    );
    assert_eq!(
        VideoGeometry::new(
            frame,
            Rectangle {
                left: u32::MAX,
                ..shown
            }
        ),
        Err(GeometryError::ShownAreaOutsideFrame)
    );
    assert!(VideoGeometry::new(frame, shown).is_ok());
}
