// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use super::{
    APP, CREDIT, FULL_LEVEL, MEMORY, Session, decisions, dithered_around, frames, last_level,
    level, lowered_under_a_foreground_at_full_level, packet, song, vehicle_formats,
};
use crate::test_support::{Halving, MemoryRing, NotHalf, Writer, one_page, stereo, tone};
use crate::{
    DeviceOutputId, Effect, FormatNotPlayable, Gain, HostedAudio, MixLayer, NotPlayableOnVehicle,
    PcmFormat, SampleEncoding, StreamCall, StreamEnd, VehicleAudioCommand, VehicleAudioEvent,
    VehicleFocus,
};

const MUSIC: DeviceOutputId = DeviceOutputId::new(1);
const NAVIGATION: DeviceOutputId = DeviceOutputId::new(2);

fn song_format() -> PcmFormat {
    PcmFormat::try_from(song()).unwrap_or_else(|_| panic!("librehup plays the song"))
}

fn play(session: &mut Session, output: DeviceOutputId) -> Writer {
    let ring = MemoryRing::new(one_page(4 * packet()));
    let played = session
        .audio
        .play_device_output(output, song_format(), ring.clone(), session.now);
    assert_eq!(played, Ok(()));
    Writer::new(ring)
}

fn gain(left: f32, right: f32) -> Gain {
    Gain::new(left, right).unwrap_or_else(|_| panic!("{left} and {right} are gains"))
}

fn sides(effects: &[Effect]) -> (Vec<i16>, Vec<i16>) {
    frames(effects)
        .concat()
        .as_chunks::<4>()
        .0
        .iter()
        .map(|[l0, l1, r0, r1]| {
            (
                i16::from_le_bytes([*l0, *l1]),
                i16::from_le_bytes([*r0, *r1]),
            )
        })
        .unzip()
}

#[test]
fn device_outputs_play_together_each_at_its_own_gain() {
    let mut session = Session::new(CREDIT);
    let mut music = play(&mut session, MUSIC);
    let mut navigation = play(&mut session, NAVIGATION);
    music.write(&tone(4_000, 2 * packet()));
    navigation.write(&tone(2_000, 2 * packet()));
    navigation.ring().store_gain(gain(0.5, 0.5));
    session.vehicle(VehicleAudioEvent::Focus(VehicleFocus::Gain));
    assert!(dithered_around(&session.slot(), 5_000));
}

#[test]
fn a_device_output_takes_the_gain_of_each_side_on_its_channel() {
    let mut session = Session::new(CREDIT);
    let mut music = play(&mut session, MUSIC);
    music.write(&tone(FULL_LEVEL, 2 * packet()));
    music.ring().store_gain(gain(1.0, 0.25));
    session.vehicle(VehicleAudioEvent::Focus(VehicleFocus::Gain));
    let (left, right) = sides(&session.slot());
    assert!(left.iter().all(|sample| sample.abs_diff(FULL_LEVEL) <= 1));
    assert!(
        right
            .iter()
            .all(|sample| sample.abs_diff(FULL_LEVEL / 4) <= 1)
    );
}

#[test]
fn device_outputs_play_lowered_under_a_foreground_stream() {
    let mut session = Session::new(CREDIT);
    let mut podcast = session.open(APP, song(), MixLayer::Foreground);
    podcast.writer.write(&tone(FULL_LEVEL, 2 * packet()));
    session.call(&podcast, StreamCall::Play);
    let mut music = play(&mut session, MUSIC);
    music.write(&tone(FULL_LEVEL, 2 * packet()));
    session.vehicle(VehicleAudioEvent::Focus(VehicleFocus::Gain));
    let lowered = last_level(&session.slot());
    assert!(
        lowered_under_a_foreground_at_full_level(lowered),
        "{lowered}"
    );
}

#[test]
fn an_ended_device_output_plays_out_and_then_releases_the_vehicle() {
    let mut session = Session::new(CREDIT);
    let mut music = play(&mut session, MUSIC);
    music.write(&tone(FULL_LEVEL, 2 * packet()));
    session.vehicle(VehicleAudioEvent::Focus(VehicleFocus::Gain));
    session.audio.end_device_output(MUSIC, session.now);
    let mut played = Vec::new();
    while session.audio.deadline().is_some() {
        played.extend(session.slot());
    }
    assert_eq!(level(&played), FULL_LEVEL);
    let decisions = decisions(played);
    assert!(decisions.contains(&Effect::Vehicle(VehicleAudioCommand::Stop)));
    assert!(decisions.contains(&Effect::Vehicle(VehicleAudioCommand::ReleaseFocus)));
    assert_eq!(music.ring().ended(), Some(StreamEnd::Gone));
}

#[test]
fn a_device_output_is_let_go_when_the_vehicle_selects_another_format() {
    let mut session = Session::new(CREDIT);
    let music = play(&mut session, MUSIC);
    session.vehicle(VehicleAudioEvent::FormatsAccepted {
        formats: vehicle_formats(),
        credit: CREDIT,
    });
    assert_eq!(music.ring().ended(), Some(StreamEnd::Gone));
}

#[test]
fn a_device_output_is_refused_while_no_vehicle_plays() {
    let mut audio: HostedAudio<MemoryRing, Halving> = HostedAudio::new(MEMORY);
    let ring = MemoryRing::new(one_page(packet()));
    assert_eq!(
        audio.play_device_output(MUSIC, song_format(), ring, Duration::ZERO),
        Err(NotPlayableOnVehicle::VehicleSilent)
    );
}

#[test]
fn a_device_output_that_cannot_be_converted_is_refused_without_a_stream_failure() {
    let mut session = Session::new(CREDIT);
    let unconvertible = PcmFormat::new(44_100, SampleEncoding::Pcm16, stereo())
        .unwrap_or_else(|_| panic!("librehup plays 44.1 kHz"));
    let ring = MemoryRing::new(one_page(packet()));
    let played = session
        .audio
        .play_device_output(MUSIC, unconvertible, ring, session.now);
    assert_eq!(
        played,
        Err(NotPlayableOnVehicle::Format(
            FormatNotPlayable::Unconvertible(NotHalf)
        ))
    );
    assert!(session.audio.take_failures().is_empty());
}

#[test]
fn a_device_output_that_ends_out_of_the_mix_leaves_at_once_and_releases_the_vehicle() {
    let mut session = Session::new(CREDIT);
    let mut music = play(&mut session, MUSIC);
    music.write(&tone(FULL_LEVEL, 2 * packet()));
    assert!(
        session
            .effects()
            .contains(&Effect::Vehicle(VehicleAudioCommand::RequestFocus))
    );
    session.audio.end_device_output(MUSIC, session.now);
    assert_eq!(
        session.effects(),
        [Effect::Vehicle(VehicleAudioCommand::ReleaseFocus)]
    );
    assert_eq!(music.ring().ended(), Some(StreamEnd::Gone));
}
