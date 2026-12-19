// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use librehup_hosted_audio::{
    Effect, NotPlayableOnVehicle, VehicleAudioChannel, VehicleAudioCommand, VehicleAudioEvent,
};

use super::{DeviceOutputs, PlayRefusal, RegisteredStream, StreamId};
use crate::event::Registration;
use crate::format::{PCM_8_BIT, PCM_16_BIT, RingFormatRefusal};
use crate::test_memory::{full_ring_of_one_second, opened, playing_vehicle, silent_vehicle};

const SECOND: Duration = Duration::from_secs(1);
const RATE: u32 = 48_000;

const fn stream(id: i32) -> RegisteredStream {
    RegisteredStream {
        registration: Registration::new(1, VehicleAudioChannel::Media),
        stream: StreamId::new(id),
    }
}

#[test]
fn consumes_a_ring_in_a_refused_format_at_its_own_rate_until_its_stream_goes() {
    let mut audio = playing_vehicle();
    let mut outputs = DeviceOutputs::new();
    let memory = full_ring_of_one_second(PCM_8_BIT, RATE);
    assert_eq!(
        outputs.play(stream(1), opened(&memory), &mut audio, Duration::ZERO),
        Err(PlayRefusal::Format(RingFormatRefusal::Encoding(PCM_8_BIT)))
    );
    assert_eq!(outputs.deadline(), Some(SECOND / 2));
    outputs.consume_due(&mut audio, SECOND / 4);
    assert_eq!(memory.read_position(), u64::from(RATE / 4));
    outputs.consume_due(&mut audio, SECOND);
    assert_eq!(memory.read_position(), u64::from(RATE));
    outputs.end(stream(1), &mut audio, SECOND);
    assert_eq!(outputs.deadline(), None);
}

#[test]
fn consumes_a_ring_that_arrives_while_no_vehicle_plays() {
    let mut audio = silent_vehicle();
    let mut outputs = DeviceOutputs::new();
    let memory = full_ring_of_one_second(PCM_16_BIT, RATE);
    assert_eq!(
        outputs.play(stream(1), opened(&memory), &mut audio, Duration::ZERO),
        Err(PlayRefusal::Hosted(NotPlayableOnVehicle::VehicleSilent))
    );
    outputs.consume_due(&mut audio, Duration::ZERO);
    outputs.consume_due(&mut audio, SECOND / 2);
    assert_eq!(memory.read_position(), u64::from(RATE / 2));
}

#[test]
fn keeps_the_rate_of_the_ring_over_wakes_shorter_than_a_frame_apart() {
    let mut audio = silent_vehicle();
    let mut outputs = DeviceOutputs::new();
    let rate = 44_100;
    let memory = full_ring_of_one_second(PCM_16_BIT, rate);
    assert!(
        outputs
            .play(stream(1), opened(&memory), &mut audio, Duration::ZERO)
            .is_err()
    );
    outputs.consume_due(&mut audio, Duration::ZERO);
    for wake in 1..=40_000 {
        outputs.consume_due(&mut audio, Duration::from_micros(wake * 25));
    }
    assert_eq!(memory.read_position(), u64::from(rate));
}

#[test]
fn leaves_a_ring_that_the_hosted_audio_plays_to_it_and_takes_it_over_once_let_go() {
    let mut audio = playing_vehicle();
    let mut outputs = DeviceOutputs::new();
    let memory = full_ring_of_one_second(PCM_16_BIT, RATE);
    assert_eq!(
        outputs.play(stream(1), opened(&memory), &mut audio, Duration::ZERO),
        Ok(())
    );
    outputs.consume_due(&mut audio, SECOND);
    assert_eq!((outputs.deadline(), memory.read_position()), (None, 0));
    audio.vehicle(VehicleAudioEvent::Ended, SECOND);
    outputs.consume_due(&mut audio, SECOND);
    outputs.consume_due(&mut audio, 2 * SECOND);
    assert_eq!(memory.read_position(), u64::from(RATE));
}

#[test]
fn ends_a_played_output_once_its_ring_closes() {
    let mut audio = playing_vehicle();
    let mut outputs = DeviceOutputs::new();
    let memory = full_ring_of_one_second(PCM_16_BIT, RATE);
    assert_eq!(
        outputs.play(stream(1), opened(&memory), &mut audio, Duration::ZERO),
        Ok(())
    );
    assert_eq!(
        audio.take_effects(),
        [Effect::Vehicle(VehicleAudioCommand::RequestFocus)]
    );
    memory.close();
    outputs.consume_due(&mut audio, SECOND);
    assert_eq!(
        audio.take_effects(),
        [Effect::Vehicle(VehicleAudioCommand::ReleaseFocus)]
    );
    outputs.consume_due(&mut audio, 2 * SECOND);
    assert_eq!((outputs.deadline(), memory.read_position()), (None, 0));
}

#[test]
fn drops_an_unplayed_stream_once_its_ring_closes() {
    let mut audio = playing_vehicle();
    let mut outputs = DeviceOutputs::new();
    let memory = full_ring_of_one_second(PCM_8_BIT, RATE);
    assert!(
        outputs
            .play(stream(1), opened(&memory), &mut audio, Duration::ZERO)
            .is_err()
    );
    memory.close();
    outputs.consume_due(&mut audio, SECOND);
    assert_eq!((outputs.deadline(), memory.read_position()), (None, 0));
}

#[test]
fn tracks_concurrent_streams_independently_by_stream_id() {
    let mut audio = playing_vehicle();
    let mut outputs = DeviceOutputs::new();
    let first = full_ring_of_one_second(PCM_16_BIT, RATE);
    let second = full_ring_of_one_second(PCM_16_BIT, RATE);
    assert_eq!(
        outputs.play(stream(10), opened(&first), &mut audio, Duration::ZERO),
        Ok(())
    );
    assert_eq!(
        audio.take_effects(),
        [Effect::Vehicle(VehicleAudioCommand::RequestFocus)]
    );
    assert_eq!(
        outputs.play(stream(11), opened(&second), &mut audio, Duration::ZERO),
        Ok(())
    );
    assert_eq!(audio.take_effects(), []);
    outputs.end(stream(10), &mut audio, SECOND);
    assert_eq!(audio.take_effects(), []);
    outputs.end(stream(11), &mut audio, SECOND);
    assert_eq!(
        audio.take_effects(),
        [Effect::Vehicle(VehicleAudioCommand::ReleaseFocus)]
    );
}

#[test]
fn reopens_the_same_stream_id_after_closing_it() {
    let mut audio = playing_vehicle();
    let mut outputs = DeviceOutputs::new();
    let first = full_ring_of_one_second(PCM_16_BIT, RATE);
    assert_eq!(
        outputs.play(stream(10), opened(&first), &mut audio, Duration::ZERO),
        Ok(())
    );
    assert_eq!(
        audio.take_effects(),
        [Effect::Vehicle(VehicleAudioCommand::RequestFocus)]
    );
    outputs.end(stream(10), &mut audio, SECOND);
    assert_eq!(
        audio.take_effects(),
        [Effect::Vehicle(VehicleAudioCommand::ReleaseFocus)]
    );

    let reopened = full_ring_of_one_second(PCM_16_BIT, RATE);
    assert_eq!(
        outputs.play(stream(10), opened(&reopened), &mut audio, SECOND),
        Ok(())
    );
    assert_eq!(
        audio.take_effects(),
        [Effect::Vehicle(VehicleAudioCommand::RequestFocus)]
    );
    outputs.end(stream(10), &mut audio, 2 * SECOND);
    assert_eq!(
        audio.take_effects(),
        [Effect::Vehicle(VehicleAudioCommand::ReleaseFocus)]
    );
}

#[test]
fn replaces_a_live_stream_when_the_same_stream_id_opens_again_without_closing() {
    let mut audio = playing_vehicle();
    let mut outputs = DeviceOutputs::new();
    let first = full_ring_of_one_second(PCM_8_BIT, RATE);
    assert!(
        outputs
            .play(stream(10), opened(&first), &mut audio, Duration::ZERO)
            .is_err()
    );
    let replacement = full_ring_of_one_second(PCM_16_BIT, RATE);
    assert_eq!(
        outputs.play(stream(10), opened(&replacement), &mut audio, Duration::ZERO),
        Ok(())
    );
    assert_eq!(
        audio.take_effects(),
        [Effect::Vehicle(VehicleAudioCommand::RequestFocus)]
    );
    outputs.consume_due(&mut audio, SECOND);
    assert_eq!(first.read_position(), 0);
    assert_eq!(outputs.deadline(), None);
    outputs.end(stream(10), &mut audio, SECOND);
    assert_eq!(
        audio.take_effects(),
        [Effect::Vehicle(VehicleAudioCommand::ReleaseFocus)]
    );
}
