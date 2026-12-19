// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use super::{
    APP, CREDIT, Session, decisions, format, frames, halved, hires, hires_packet, packet, playing,
    start_size, stored,
};
use crate::test_support::{NotHalf, at, pattern};
use crate::{
    Away, ContractBreach, Count, Effect, FormatRefusal, MixLayer, Position, Refusal,
    SampleEncoding, SentFormatRefusal, Source, StreamCall, StreamEnd, StreamFailure, StreamFault,
    VehicleAudioCommand, VehicleAudioEvent, VehicleFocus,
};

#[test]
fn refuses_a_format_outside_the_contract() {
    let mut session = Session::new(CREDIT);
    let refused = session.audio.open(
        APP,
        format(384_000, SampleEncoding::Float),
        MixLayer::Foreground,
        Duration::ZERO,
    );
    assert!(matches!(
        refused,
        Err(Refusal::Unsupported(SentFormatRefusal::Format(
            FormatRefusal::SampleRate(384_000)
        )))
    ));
}

#[test]
fn refuses_a_format_that_the_converter_fails_on() {
    let mut session = Session::new(CREDIT);
    let refused = session.audio.open(
        APP,
        format(44_100, SampleEncoding::Pcm16),
        MixLayer::Foreground,
        Duration::ZERO,
    );
    assert_eq!(refused, Err(Refusal::Unconvertible));
    assert!(matches!(
        session.audio.take_failures()[..],
        [StreamFailure {
            source: Source::App(APP),
            fault: StreamFault::Convert(NotHalf)
        }]
    ));
}

#[test]
fn converts_a_stream_off_the_format_of_the_vehicle() {
    let mut session = Session::new(CREDIT);
    let mut player = session.open(APP, hires(), MixLayer::Foreground);
    assert_eq!(
        player.size.bytes(),
        (4 * hires_packet()).div_ceil(4096) * 4096
    );
    player.writer.write_pattern(2 * hires_packet());
    session.call(&player, StreamCall::Play);
    session.vehicle(VehicleAudioEvent::Focus(VehicleFocus::Gain));
    let sent = frames(&session.slot());
    assert_eq!(sent.concat(), halved(&pattern(0, 2 * hires_packet())));
}

#[test]
fn a_flush_drops_the_queued_audio_and_plays_on_from_the_write_position() {
    let (mut session, mut player) = playing();
    let generation = session.audio.flush(player.stream, session.now);
    assert_eq!(generation.map(Count::get), Some(1));
    let block = player.played();
    assert_eq!(
        (Some(block.generation), block.position, block.advancing),
        (generation, at(4 * packet()), false)
    );
    player.writer.write_pattern(2 * packet());
    let mut sent = frames(&session.slot());
    sent.extend(frames(&session.slot()));
    assert_eq!(sent.concat(), pattern(4 * packet(), 2 * packet()));
}

#[test]
fn a_format_change_converts_the_bytes_after_it() {
    let (mut session, mut player) = playing();
    for _ in 0..2 {
        assert_eq!(frames(&session.slot()).len(), 1);
    }
    let from = player.writer.position();
    session
        .audio
        .change_format(player.stream, Ok(at(from)), hires(), session.now);
    player.writer.write_pattern(hires_packet());
    assert_eq!(
        frames(&session.slot()),
        [halved(&pattern(from, hires_packet()))]
    );
}

#[test]
fn a_format_change_elsewhere_than_the_write_position_breaks_the_stream() {
    let (mut session, player) = playing();
    session
        .audio
        .change_format(player.stream, Ok(Position::START), hires(), session.now);
    assert_eq!(player.writer.ring().ended(), Some(StreamEnd::Invalid));
    let away = Away {
        sent: Position::START,
        written: at(player.writer.position()),
    };
    assert!(matches!(
        session.audio.take_failures()[..],
        [StreamFailure {
            fault: StreamFault::Breach(ContractBreach::FormatChangeAway(breach)),
            ..
        }] if breach == away
    ));
    assert_eq!(
        session.effects(),
        [
            Effect::Vehicle(VehicleAudioCommand::Stop),
            Effect::Vehicle(VehicleAudioCommand::ReleaseFocus)
        ]
    );
}

#[test]
fn a_format_change_that_the_converter_fails_on_ends_the_stream() {
    let (mut session, player) = playing();
    session.audio.change_format(
        player.stream,
        Ok(at(player.writer.position())),
        format(44_100, SampleEncoding::Pcm16),
        session.now,
    );
    assert!(matches!(
        session.audio.take_failures()[..],
        [StreamFailure {
            fault: StreamFault::Convert(NotHalf),
            ..
        }]
    ));
    assert_eq!(player.writer.ring().ended(), Some(StreamEnd::Gone));
}

#[test]
fn a_write_position_past_the_room_of_the_ring_breaks_the_stream() {
    let (mut session, player) = playing();
    let past = player.writer.position() + start_size();
    player.writer.ring().store_write_position(stored(past));
    assert_eq!(
        decisions(session.slot()),
        [
            Effect::Vehicle(VehicleAudioCommand::Stop),
            Effect::Vehicle(VehicleAudioCommand::ReleaseFocus)
        ]
    );
    assert_eq!(player.writer.ring().ended(), Some(StreamEnd::Invalid));
    assert_eq!(session.audio.deadline(), None);
}
