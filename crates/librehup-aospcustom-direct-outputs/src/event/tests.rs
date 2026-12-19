// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::convert::Infallible;
use std::time::Duration;

use super::{DirectOutputEvent, Registration};
use librehup_hosted_audio::{VehicleAudioChannel, VehicleAudioEvent};

use crate::format::{PCM_8_BIT, PCM_16_BIT};
use crate::outputs::{DeviceOutputs, StreamId};
use crate::test_memory::{HeapMemory, full_ring_of_one_second, opened, playing_vehicle};

type Event = DirectOutputEvent<HeapMemory, Infallible>;

const SECOND: Duration = Duration::from_secs(1);
const FIRST: Registration = Registration::new(1, VehicleAudioChannel::Media);
const SECOND_REGISTRATION: Registration = Registration::new(2, VehicleAudioChannel::Media);
const STREAM: StreamId = StreamId::new(1);
const OTHER_STREAM: StreamId = StreamId::new(2);

#[test]
fn ends_every_stream_of_an_ended_registration_and_ignores_its_late_events() {
    let mut audio = playing_vehicle();
    let mut outputs = DeviceOutputs::new();
    let memory = full_ring_of_one_second(PCM_16_BIT, 48_000);
    let opened_event = Event::opened(FIRST, STREAM, Ok(opened(&memory)));
    assert!(
        opened_event
            .record(&mut outputs, &mut audio, Duration::ZERO)
            .is_ok()
    );
    let ended = Event::ended(FIRST, 2);
    assert!(ended.record(&mut outputs, &mut audio, SECOND).is_ok());
    let late = full_ring_of_one_second(PCM_16_BIT, 48_000);
    let late_opened = Event::opened(FIRST, STREAM, Ok(opened(&late)));
    assert!(late_opened.record(&mut outputs, &mut audio, SECOND).is_ok());
    outputs.consume_due(&mut audio, 2 * SECOND);
    assert_eq!(outputs.deadline(), None);
    assert_eq!(late.read_position(), 0);
}

#[test]
fn plays_the_streams_of_a_later_registration() {
    let mut audio = playing_vehicle();
    let mut outputs = DeviceOutputs::new();
    assert!(
        Event::ended(FIRST, 2)
            .record(&mut outputs, &mut audio, Duration::ZERO)
            .is_ok()
    );
    let memory = full_ring_of_one_second(PCM_16_BIT, 48_000);
    let opened_event = Event::opened(SECOND_REGISTRATION, STREAM, Ok(opened(&memory)));
    assert!(
        opened_event
            .record(&mut outputs, &mut audio, Duration::ZERO)
            .is_ok()
    );
    let closed = Event::closed(FIRST, STREAM);
    assert!(closed.record(&mut outputs, &mut audio, SECOND).is_ok());
    audio.vehicle(VehicleAudioEvent::Ended, SECOND);
    outputs.consume_due(&mut audio, SECOND);
    outputs.consume_due(&mut audio, 2 * SECOND);
    assert_eq!(memory.read_position(), 48_000);
}

#[test]
fn ends_only_the_streams_of_the_ended_registration() {
    let mut audio = playing_vehicle();
    let mut outputs = DeviceOutputs::new();
    let kept = full_ring_of_one_second(PCM_8_BIT, 48_000);
    let opened_event = Event::opened(FIRST, STREAM, Ok(opened(&kept)));
    assert!(
        opened_event
            .record(&mut outputs, &mut audio, Duration::ZERO)
            .is_err()
    );
    let ended = full_ring_of_one_second(PCM_16_BIT, 48_000);
    let opened_event = Event::opened(SECOND_REGISTRATION, STREAM, Ok(opened(&ended)));
    assert!(
        opened_event
            .record(&mut outputs, &mut audio, Duration::ZERO)
            .is_ok()
    );
    let second_ended = Event::ended(SECOND_REGISTRATION, 1);
    assert!(
        second_ended
            .record(&mut outputs, &mut audio, Duration::ZERO)
            .is_ok()
    );
    outputs.consume_due(&mut audio, SECOND);
    assert_eq!(kept.read_position(), 48_000);
    let closed = Event::closed(FIRST, STREAM);
    assert!(closed.record(&mut outputs, &mut audio, SECOND).is_ok());
    assert_eq!(outputs.deadline(), None);
}

#[test]
fn closing_one_stream_keeps_other_streams_of_the_same_registration() {
    let mut audio = playing_vehicle();
    let mut outputs = DeviceOutputs::new();
    let closed_ring = full_ring_of_one_second(PCM_8_BIT, 48_000);
    let kept_ring = full_ring_of_one_second(PCM_8_BIT, 48_000);
    assert!(
        Event::opened(FIRST, STREAM, Ok(opened(&closed_ring)))
            .record(&mut outputs, &mut audio, Duration::ZERO)
            .is_err()
    );
    assert!(
        Event::opened(FIRST, OTHER_STREAM, Ok(opened(&kept_ring)))
            .record(&mut outputs, &mut audio, Duration::ZERO)
            .is_err()
    );
    assert!(
        Event::closed(FIRST, STREAM)
            .record(&mut outputs, &mut audio, Duration::ZERO)
            .is_ok()
    );
    outputs.consume_due(&mut audio, SECOND);
    assert_eq!(closed_ring.read_position(), 0);
    assert_eq!(kept_ring.read_position(), 48_000);
}

#[test]
fn advancing_the_ended_watermark_prunes_older_registrations_while_ignoring_their_late_events() {
    let mut audio = playing_vehicle();
    let mut outputs = DeviceOutputs::new();
    let third = Registration::new(3, VehicleAudioChannel::Media);
    assert!(
        Event::ended(SECOND_REGISTRATION, 1)
            .record(&mut outputs, &mut audio, Duration::ZERO)
            .is_ok()
    );
    assert!(
        Event::ended(FIRST, 3)
            .record(&mut outputs, &mut audio, Duration::ZERO)
            .is_ok()
    );
    assert!(outputs.has_ended(FIRST));
    assert!(outputs.has_ended(SECOND_REGISTRATION));
    assert!(!outputs.has_ended(third));
    let late = full_ring_of_one_second(PCM_16_BIT, 48_000);
    assert!(
        Event::opened(SECOND_REGISTRATION, STREAM, Ok(opened(&late)))
            .record(&mut outputs, &mut audio, Duration::ZERO)
            .is_ok()
    );
    let live = full_ring_of_one_second(PCM_16_BIT, 48_000);
    assert!(
        Event::opened(third, STREAM, Ok(opened(&live)))
            .record(&mut outputs, &mut audio, Duration::ZERO)
            .is_ok()
    );
    audio.vehicle(VehicleAudioEvent::Ended, SECOND);
    outputs.consume_due(&mut audio, SECOND);
    outputs.consume_due(&mut audio, 2 * SECOND);
    assert_eq!(late.read_position(), 0);
    assert_eq!(live.read_position(), 48_000);
}

#[test]
fn an_event_tells_the_channel_of_its_registration() {
    let guidance = Registration::new(7, VehicleAudioChannel::Guidance);
    assert_eq!(
        Event::closed(guidance, STREAM).channel(),
        VehicleAudioChannel::Guidance
    );
}
