// SPDX-License-Identifier: GPL-3.0-only
use librehup_aap_input::{Event, PointerEvent, Position, Rectangle, Size, TouchAction, TouchDrop};

use super::support::{Harness, INPUT_REPORT, geometry};

fn actions(events: Vec<Event>) -> Vec<(TouchAction, u32)> {
    events
        .into_iter()
        .map(|event| match event {
            Event::Pointer(pointer) => (pointer.action, pointer.pointer_id),
            other => panic!("unexpected non-pointer event: {other:?}"),
        })
        .collect()
}

fn pointer(action: TouchAction, pointer_id: u32, x: f64, y: f64) -> Event {
    Event::Pointer(PointerEvent {
        action,
        pointer_id,
        position: Position { x, y },
    })
}

#[test]
fn two_pointers_move_and_lift_with_their_own_ids() {
    let mut harness = Harness::new(&[]);
    harness.ready();
    let mut events = harness.touch(Some(0), Some(0), &[(7, 10, 10)]);
    events.extend(harness.touch(Some(5), Some(1), &[(7, 10, 10), (8, 50, 50)]));
    events.extend(harness.touch(Some(2), Some(0), &[(7, 20, 20), (8, 60, 60)]));
    events.extend(harness.touch(Some(6), Some(1), &[(7, 20, 20), (8, 60, 60)]));
    events.extend(harness.touch(Some(1), Some(0), &[(7, 20, 20)]));
    assert_eq!(
        actions(events),
        [
            (TouchAction::Down, 7),
            (TouchAction::PointerDown, 8),
            (TouchAction::Move, 7),
            (TouchAction::Move, 8),
            (TouchAction::PointerUp, 8),
            (TouchAction::Up, 7),
        ]
    );
}

#[test]
fn either_pointer_can_lift_first_and_pointer_up_can_end_the_gesture() {
    let mut harness = Harness::new(&[]);
    harness.ready();
    drop(harness.touch(None, None, &[(7, 10, 10)]));
    drop(harness.touch(Some(5), Some(1), &[(7, 10, 10), (8, 50, 50)]));
    assert_eq!(
        actions(harness.touch(Some(6), Some(0), &[(7, 10, 10), (8, 50, 50)])),
        [(TouchAction::PointerUp, 7)]
    );
    assert_eq!(
        actions(harness.touch(Some(2), Some(0), &[(8, 70, 70)])),
        [(TouchAction::Move, 8)]
    );
    assert_eq!(
        actions(harness.touch(Some(6), Some(0), &[(8, 70, 70)])),
        [(TouchAction::Up, 8)]
    );
}

#[test]
fn an_up_ends_the_gesture_and_cancels_every_other_pointer() {
    let mut harness = Harness::new(&[]);
    harness.ready();
    drop(harness.touch(None, None, &[(7, 10, 10)]));
    drop(harness.touch(Some(5), Some(1), &[(7, 10, 10), (8, 50, 50)]));
    assert_eq!(
        actions(harness.touch(Some(1), Some(0), &[(7, 10, 10), (8, 50, 50)])),
        [(TouchAction::Up, 7), (TouchAction::Cancel, 8)]
    );
}

#[test]
fn cancel_and_a_new_first_down_cancel_existing_pointers_first() {
    let mut harness = Harness::new(&[]);
    harness.ready();
    drop(harness.touch(None, None, &[(7, 10, 10)]));
    drop(harness.touch(Some(5), Some(1), &[(7, 10, 10), (8, 50, 50)]));
    assert_eq!(
        actions(harness.touch(Some(3), None, &[])),
        [(TouchAction::Cancel, 7), (TouchAction::Cancel, 8)]
    );

    drop(harness.touch(None, None, &[(7, 10, 10)]));
    assert_eq!(
        actions(harness.touch(None, None, &[(9, 30, 30)])),
        [(TouchAction::Cancel, 7), (TouchAction::Down, 9)]
    );
}

#[test]
fn invalid_reports_cancel_before_their_verdict() {
    let cases = [
        (
            Some(2),
            Some(0),
            vec![(9, 10, 10)],
            TouchDrop::UnknownPointer,
        ),
        (Some(5), Some(0), vec![(7, 10, 10)], TouchDrop::AlreadyDown),
        (Some(0), Some(0), vec![], TouchDrop::Empty),
        (
            Some(4),
            Some(0),
            vec![(7, 10, 10)],
            TouchDrop::UnknownAction(4),
        ),
        (Some(0), Some(0), vec![(7, 801, 10)], TouchDrop::OutOfRange),
        (
            Some(2),
            Some(0),
            vec![(7, 20, 20), (7, 30, 30)],
            TouchDrop::DuplicatePointer,
        ),
        (
            Some(2),
            Some(1),
            vec![(7, 20, 20)],
            TouchDrop::UnknownPointer,
        ),
    ];
    for (action, index, pointers, reason) in cases {
        let mut harness = Harness::new(&[]);
        harness.ready();
        drop(harness.touch(None, None, &[(7, 10, 10)]));
        let events = harness.touch(action, index, &pointers);
        assert_eq!(
            events,
            [
                pointer(TouchAction::Cancel, 7, 10.0 / 800.0, 10.0 / 480.0),
                Event::TouchDropped(reason),
            ],
            "reason {reason:?}"
        );
    }
}

#[test]
fn malformed_reports_cancel_and_the_next_gesture_still_works() {
    let mut harness = Harness::new(&[]);
    harness.ready();
    drop(harness.touch(None, None, &[(7, 10, 10)]));
    assert_eq!(
        harness.receive(INPUT_REPORT, &[0xff]),
        [
            pointer(TouchAction::Cancel, 7, 10.0 / 800.0, 10.0 / 480.0),
            Event::TouchDropped(TouchDrop::Malformed),
        ]
    );
    assert_eq!(
        actions(harness.touch(None, None, &[(8, 20, 20)])),
        [(TouchAction::Down, 8)]
    );
}

#[test]
fn touch_requires_binding_and_started_video() {
    let mut harness = Harness::new(&[]);
    drop(harness.opened());
    assert_eq!(
        harness.touch(None, None, &[(7, 10, 10)]),
        [Event::TouchDropped(TouchDrop::NotReady)]
    );
    harness.bind();
    assert_eq!(
        harness.touch(None, None, &[(7, 10, 10)]),
        [Event::TouchDropped(TouchDrop::NoVideo)]
    );
    drop(harness.video(true));
    assert_eq!(
        actions(harness.touch(None, None, &[(7, 10, 10)])),
        [(TouchAction::Down, 7)]
    );
    assert_eq!(actions(harness.video(false)), [(TouchAction::Cancel, 7)]);
    assert_eq!(
        harness.touch(None, None, &[(8, 20, 20)]),
        [Event::TouchDropped(TouchDrop::NoVideo)]
    );
}

#[test]
fn shown_area_pixels_become_fractions_of_the_full_frame() {
    let mut harness = Harness::new(&[]);
    harness.ready();
    let geometry = geometry(
        Size {
            width: 1920,
            height: 1080,
        },
        Rectangle {
            left: 270,
            top: 230,
            width: 1380,
            height: 620,
        },
    );
    drop(harness.video_with(geometry, true));
    assert_eq!(
        harness.touch(None, None, &[(7, 0, 0)]),
        [pointer(
            TouchAction::Down,
            7,
            270.0 / 1920.0,
            230.0 / 1080.0
        )]
    );
    assert_eq!(
        harness.touch(Some(1), None, &[(7, 1380, 620)]),
        [pointer(TouchAction::Up, 7, 1650.0 / 1920.0, 850.0 / 1080.0)]
    );
}
