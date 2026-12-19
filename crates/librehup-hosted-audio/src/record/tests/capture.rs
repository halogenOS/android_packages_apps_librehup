// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::num::NonZeroU32;
use std::thread;

use super::{
    APP, CREDIT, FULL_LEVEL, PAGE, Session, dithered_around, frames, last_level, level,
    lowered_under_a_foreground_at_full_level, packet, song, vehicle_format,
};
use crate::test_support::{chunk, pattern, stereo, tone};
use crate::{
    AudioCall, Capture, CaptureActivity, CaptureEnded, CaptureRefusal, CaptureWriter, Effect,
    MixLayer, PcmFormat, Refusal, SampleEncoding, StreamCall, VehicleAudioCommand,
    VehicleAudioEvent, VehicleChannels, VehicleEncoding, VehicleFocus, VehicleFormat,
    VehicleFormats,
};

const EIGHT: NonZeroU32 = match NonZeroU32::new(8) {
    Some(credit) => credit,
    None => panic!(),
};

fn capture_in_chunks(session: &mut Session, bytes: u64) -> Capture {
    let Ok(capture) = session.audio.capture(
        vehicle_format().pcm(),
        chunk(bytes),
        CaptureActivity::Continuous,
        session.now,
    ) else {
        panic!("the capture opens");
    };
    capture
}

fn capture(session: &mut Session) -> Capture {
    capture_in_chunks(session, 2 * packet())
}

fn playing(session: &mut Session) -> Capture {
    let capture = capture(session);
    session.vehicle(VehicleAudioEvent::Focus(VehicleFocus::Gain));
    assert_eq!(
        session.effects(),
        [
            Effect::Vehicle(VehicleAudioCommand::RequestFocus),
            Effect::Vehicle(VehicleAudioCommand::Start(vehicle_format()))
        ]
    );
    capture
}

fn write(writer: &mut CaptureWriter, bytes: Vec<u8>) {
    assert_eq!(writer.write(bytes), Ok(()));
}

fn dropped_chunks(session: &mut Session) -> Vec<u64> {
    session
        .audio
        .take_dropped()
        .into_iter()
        .map(|dropped| dropped.chunks.get())
        .collect()
}

#[test]
fn captured_audio_reaches_the_vehicle_unchanged_once_the_vehicle_grants_the_focus() {
    let mut session = Session::new(CREDIT);
    let mut capture = capture(&mut session);
    assert_eq!(
        session.effects(),
        [Effect::Vehicle(VehicleAudioCommand::RequestFocus)]
    );
    session.vehicle(VehicleAudioEvent::Focus(VehicleFocus::Gain));
    assert_eq!(
        session.effects(),
        [Effect::Vehicle(
            VehicleAudioCommand::Start(vehicle_format())
        )]
    );
    thread::scope(|scope| {
        let writing = scope.spawn(|| write(&mut capture.writer, pattern(0, 2 * packet())));
        let Ok(()) = writing.join() else {
            panic!("the writing thread ends");
        };
    });
    assert_eq!(frames(&session.slot()).concat(), pattern(0, 2 * packet()));
}

#[test]
fn a_chunk_larger_than_the_credit_of_the_vehicle_reaches_the_vehicle() {
    let mut session = Session::new(CREDIT);
    let mut capture = capture_in_chunks(&mut session, 6 * packet());
    session.vehicle(VehicleAudioEvent::Focus(VehicleFocus::Gain));
    write(&mut capture.writer, pattern(0, 6 * packet()));
    assert_eq!(frames(&session.slot()).concat(), pattern(0, 2 * packet()));
}

#[test]
fn every_chunk_that_fits_into_the_ring_reaches_the_vehicle_before_the_first_slot_reads() {
    let mut session = Session::new(EIGHT);
    let mut capture = playing(&mut session);
    let chunk_bytes = 2 * packet();
    let chunks = PAGE.start_size(EIGHT, vehicle_format().pcm()).bytes() / chunk_bytes;
    let written = pattern(0, chunks * chunk_bytes);
    for bytes in written.chunks(chunk(chunk_bytes).get()) {
        write(&mut capture.writer, bytes.to_vec());
    }
    let mut played = Vec::new();
    while played.len() < written.len() {
        let sent = frames(&session.slot()).concat();
        assert!(
            !sent.is_empty(),
            "the vehicle hears the rest of the capture"
        );
        played.extend(sent);
    }
    assert_eq!(played, written);
    assert_eq!(dropped_chunks(&mut session), [0; 0]);
}

#[test]
fn an_overflow_over_several_slots_is_reported_once_with_every_chunk_it_dropped() {
    let mut session = Session::new(CREDIT);
    let mut capture = playing(&mut session);
    for _ in 0..5 {
        write(&mut capture.writer, tone(0, 2 * packet()));
    }
    let _overflowing = session.slot();
    assert_eq!(dropped_chunks(&mut session), [0; 0]);
    write(&mut capture.writer, tone(0, 2 * packet()));
    let _overflow_ended = session.slot();
    assert_eq!(dropped_chunks(&mut session), [3]);
    let _after = session.slot();
    assert_eq!(dropped_chunks(&mut session), [0; 0]);
}

#[test]
fn the_writer_learns_that_librehup_ended_the_capture() {
    let mut session = Session::new(CREDIT);
    let mut first = capture(&mut session);
    let mut second = capture(&mut session);
    assert_eq!(first.writer.write(tone(0, packet())), Err(CaptureEnded));
    assert_eq!(second.writer.write(tone(0, packet())), Ok(()));
    session.vehicle(VehicleAudioEvent::Ended);
    assert_eq!(second.writer.write(tone(0, packet())), Err(CaptureEnded));
}

#[test]
fn a_refused_capture_leaves_the_running_capture_playing() {
    let mut session = Session::new(CREDIT);
    let mut capture = playing(&mut session);
    let Ok(unconvertible) = PcmFormat::new(44_100, SampleEncoding::Pcm16, stereo()) else {
        panic!("librehup plays 44.1 kHz");
    };
    let refused = session.audio.capture(
        unconvertible,
        chunk(2 * packet()),
        CaptureActivity::Continuous,
        session.now,
    );
    assert!(matches!(
        refused,
        Err(CaptureRefusal::Stream(Refusal::Unconvertible))
    ));
    write(&mut capture.writer, tone(FULL_LEVEL, 2 * packet()));
    assert_eq!(level(&session.slot()), FULL_LEVEL);
}

#[test]
fn closing_the_capture_gives_the_focus_of_the_vehicle_back() {
    let mut session = Session::new(CREDIT);
    let mut capture = playing(&mut session);
    session.audio.close_capture(capture.stream, session.now);
    assert_eq!(
        session.effects(),
        [
            Effect::Vehicle(VehicleAudioCommand::Stop),
            Effect::Vehicle(VehicleAudioCommand::ReleaseFocus)
        ]
    );
    assert_eq!(capture.writer.write(tone(0, packet())), Err(CaptureEnded));
}

#[test]
fn a_hosted_app_cannot_close_the_capture() {
    let mut session = Session::new(CREDIT);
    let mut capture = playing(&mut session);
    session
        .audio
        .call(capture.stream, StreamCall::Close, session.now);
    assert_eq!(session.effects(), []);
    write(&mut capture.writer, tone(FULL_LEVEL, 2 * packet()));
    assert_eq!(level(&session.slot()), FULL_LEVEL);
}

#[test]
fn captured_audio_comes_back_current_once_the_vehicle_gives_the_focus_back() {
    let mut session = Session::new(CREDIT);
    let mut capture = playing(&mut session);
    session.vehicle(VehicleAudioEvent::Focus(VehicleFocus::Lost));
    assert_eq!(
        session.effects(),
        [
            Effect::Vehicle(VehicleAudioCommand::Stop),
            Effect::Vehicle(VehicleAudioCommand::ReleaseFocus)
        ]
    );
    for _ in 0..5 {
        write(&mut capture.writer, tone(0, 2 * packet()));
    }
    session.vehicle(VehicleAudioEvent::Focus(VehicleFocus::Gain));
    assert_eq!(
        session.effects(),
        [
            Effect::Vehicle(VehicleAudioCommand::RequestFocus),
            Effect::Vehicle(VehicleAudioCommand::Start(vehicle_format()))
        ]
    );
    write(&mut capture.writer, tone(FULL_LEVEL, 2 * packet()));
    assert_eq!(level(&session.slot()), FULL_LEVEL);
    assert_eq!(dropped_chunks(&mut session), [0; 0]);
}

#[test]
fn captured_audio_comes_back_current_once_the_capture_resumes_after_the_vehicle_took_the_focus() {
    let mut session = Session::new(CREDIT);
    let mut capture = playing(&mut session);
    session.vehicle(VehicleAudioEvent::Focus(VehicleFocus::Lost));
    assert_eq!(
        session.effects(),
        [
            Effect::Vehicle(VehicleAudioCommand::Stop),
            Effect::Vehicle(VehicleAudioCommand::ReleaseFocus)
        ]
    );
    session.audio.resume_capture(session.now);
    assert_eq!(
        session.effects(),
        [Effect::Vehicle(VehicleAudioCommand::RequestFocus)]
    );
    write(&mut capture.writer, tone(0, 2 * packet()));
    session.vehicle(VehicleAudioEvent::Focus(VehicleFocus::Gain));
    assert_eq!(
        session.effects(),
        [Effect::Vehicle(
            VehicleAudioCommand::Start(vehicle_format())
        )]
    );
    write(&mut capture.writer, tone(FULL_LEVEL, 2 * packet()));
    assert_eq!(level(&session.slot()), FULL_LEVEL);
}

#[test]
fn captured_audio_plays_on_converted_once_the_vehicle_selects_another_format() {
    let mut session = Session::new(CREDIT);
    let mut capture = playing(&mut session);
    let Ok(half_rate) = VehicleFormat::new(24_000, VehicleEncoding::Pcm16, VehicleChannels::Stereo)
    else {
        panic!("librehup plays 24 kHz");
    };
    let Some(formats) = VehicleFormats::new([half_rate]) else {
        panic!("the vehicle accepts a format");
    };
    session.vehicle(VehicleAudioEvent::FormatsAccepted {
        formats,
        credit: CREDIT,
    });
    assert_eq!(
        session.effects(),
        [
            Effect::App(APP, AudioCall::Withdraw),
            Effect::App(APP, AudioCall::Offer(half_rate)),
            Effect::Vehicle(VehicleAudioCommand::RequestFocus)
        ]
    );
    session.vehicle(VehicleAudioEvent::Focus(VehicleFocus::Gain));
    assert_eq!(
        session.effects(),
        [Effect::Vehicle(VehicleAudioCommand::Start(half_rate))]
    );
    let sent = pattern(0, 2 * packet());
    write(&mut capture.writer, sent.clone());
    let halved: Vec<u8> = sent
        .as_chunks::<8>()
        .0
        .iter()
        .flat_map(|frames| frames[..4].to_vec())
        .collect();
    assert_eq!(frames(&session.slot()).concat(), halved);
}

#[test]
fn captured_audio_crosses_back_in_once_a_background_stream_of_a_hosted_app_pauses() {
    let mut session = Session::new(CREDIT);
    let mut capture = playing(&mut session);
    let mut music = session.open(APP, song(), MixLayer::Background);
    music.writer.write(&tone(0, 3 * packet()));
    session.call(&music, StreamCall::Play);
    assert!(dithered_around(&session.slot(), 0));
    session.call(&music, StreamCall::Pause);
    let back = (0..30).find_map(|_| {
        write(&mut capture.writer, tone(FULL_LEVEL, packet()));
        (frames(&session.slot()).concat() == tone(FULL_LEVEL, packet())).then_some(())
    });
    assert_eq!(back, Some(()), "the captured audio comes back untouched");
    write(&mut capture.writer, tone(FULL_LEVEL, packet()));
    assert_eq!(frames(&session.slot()).concat(), tone(FULL_LEVEL, packet()));
    assert!(!music.played().advancing);
}

#[test]
fn captured_audio_plays_lowered_under_a_foreground_stream_of_a_hosted_app() {
    let mut session = Session::new(CREDIT);
    let mut capture = playing(&mut session);
    write(&mut capture.writer, tone(FULL_LEVEL, 3 * packet()));
    assert_eq!(level(&session.slot()), FULL_LEVEL);

    let mut podcast = session.open(APP, song(), MixLayer::Foreground);
    podcast.writer.write(&tone(FULL_LEVEL, 3 * packet()));
    session.call(&podcast, StreamCall::Play);
    let lowered = last_level(&session.slot());
    assert!(
        lowered_under_a_foreground_at_full_level(lowered),
        "{lowered}"
    );

    session.call(&podcast, StreamCall::Close);
    let back = (0..1_000).find_map(|_| {
        write(&mut capture.writer, tone(FULL_LEVEL, packet()));
        let sent = frames(&session.slot()).concat();
        (sent == tone(FULL_LEVEL, packet())).then_some(())
    });
    assert_eq!(back, Some(()), "the captured audio comes back to its level");
}
