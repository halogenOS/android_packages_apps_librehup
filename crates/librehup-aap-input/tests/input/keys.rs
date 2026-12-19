// SPDX-License-Identifier: GPL-3.0-only
use librehup_aap_input::{Event, Key, KeyEvent};
use librehup_media_core::MediaAction;
use ndk_sys::{
    AKEYCODE_BACK, AKEYCODE_DPAD_CENTER, AKEYCODE_MEDIA_FAST_FORWARD, AKEYCODE_MEDIA_PLAY_PAUSE,
    AKEYCODE_MEDIA_REWIND,
};

use super::support::{
    Harness, INPUT_REPORT, KEY_BINDING_RESPONSE, input_report, key_event, status,
};

fn read(keys: &[(u32, bool, Option<bool>)]) -> Vec<KeyEvent> {
    let mut harness = Harness::new(&[]);
    drop(harness.opened());
    assert_eq!(
        harness.receive(KEY_BINDING_RESPONSE, &status(Some(0))),
        [Event::Ready]
    );
    let report = input_report(1, None, Some(&key_event(keys)));
    harness
        .receive(INPUT_REPORT, &report)
        .into_iter()
        .map(|event| match event {
            Event::Key(key) => key,
            other => panic!("{other:?} is not a key"),
        })
        .collect()
}

fn released(key: Key) -> KeyEvent {
    KeyEvent {
        key,
        down: false,
        long_press: None,
        bound: true,
    }
}

#[test]
fn a_media_key_of_the_vehicle_is_read_as_a_media_key() {
    let keys = read(&[(AKEYCODE_MEDIA_PLAY_PAUSE, false, None)]);

    assert!(
        matches!(
            keys[..],
            [KeyEvent {
                key: Key::Media(_),
                ..
            }]
        ),
        "{keys:?}"
    );
}

#[test]
fn rewind_and_fast_forward_are_read_as_media_keys() {
    let keys = read(&[
        (AKEYCODE_MEDIA_REWIND, false, None),
        (AKEYCODE_MEDIA_FAST_FORWARD, false, None),
    ]);

    assert_eq!(
        keys,
        [
            released(Key::Media(MediaAction::Rewind)),
            released(Key::Media(MediaAction::FastForward)),
        ]
    );
}

#[test]
fn back_and_the_media_app_key_of_the_vehicle_are_read_as_their_keys() {
    let keys = read(&[(AKEYCODE_BACK, false, None), (65_537, false, None)]);

    assert_eq!(keys, [released(Key::Back), released(Key::NowPlaying)]);
}

#[test]
fn a_key_without_a_meaning_here_is_read_as_another_key() {
    let keys = read(&[(AKEYCODE_DPAD_CENTER, false, None)]);

    assert_eq!(keys, [released(Key::Other(AKEYCODE_DPAD_CENTER))]);
}

#[test]
fn a_key_acts_only_once_it_is_released_while_the_input_is_bound() {
    for key in [Key::Back, Key::NowPlaying, Key::Media(MediaAction::Rewind)] {
        let released = released(key);

        assert_eq!(released.released_key(), Some(key));
        assert_eq!(
            KeyEvent {
                long_press: Some(true),
                ..released
            }
            .released_key(),
            Some(key)
        );
        assert_eq!(
            KeyEvent {
                down: true,
                ..released
            }
            .released_key(),
            None
        );
        assert_eq!(
            KeyEvent {
                bound: false,
                ..released
            }
            .released_key(),
            None
        );
    }
}

#[test]
fn a_media_key_asks_for_its_action_when_it_is_released_while_the_input_is_bound() {
    let play_pause = Key::Media(MediaAction::PlayPause);
    let released = released(play_pause);

    assert_eq!(released.media_action(), Some(MediaAction::PlayPause));
    assert_eq!(
        KeyEvent {
            long_press: Some(true),
            ..released
        }
        .media_action(),
        Some(MediaAction::PlayPause)
    );
    assert_eq!(
        KeyEvent {
            down: true,
            ..released
        }
        .media_action(),
        None
    );
    assert_eq!(
        KeyEvent {
            bound: false,
            ..released
        }
        .media_action(),
        None
    );
    assert_eq!(
        KeyEvent {
            key: Key::Back,
            ..released
        }
        .media_action(),
        None
    );
}
