// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use super::{
    CREDIT, FULL_LEVEL, Session, decisions, frames, level, packet, slot_length, vehicle_format,
};
use crate::test_support::{chunk, pattern, tone};
use crate::{
    Capture, CaptureActivity, CaptureWriter, Effect, VehicleAudioCommand, VehicleAudioEvent,
    VehicleFocus,
};

fn tail() -> Duration {
    2 * slot_length()
}

fn reported(session: &mut Session) -> Capture {
    let Ok(capture) = session.audio.capture(
        vehicle_format().pcm(),
        chunk(packet()),
        CaptureActivity::Reported { tail: tail() },
        session.now,
    ) else {
        panic!("the capture opens");
    };
    capture
}

fn report(session: &mut Session, capture: &Capture, active: bool) {
    session
        .audio
        .capture_active(capture.stream, active, session.now);
}

fn write(writer: &mut CaptureWriter, bytes: Vec<u8>) {
    assert_eq!(writer.write(bytes), Ok(()));
}

fn active(session: &mut Session) -> Capture {
    let capture = reported(session);
    report(session, &capture, true);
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

#[test]
fn a_reported_capture_asks_for_no_focus_until_the_platform_reports_it_active() {
    let mut session = Session::new(CREDIT);
    let mut capture = reported(&mut session);
    write(&mut capture.writer, tone(FULL_LEVEL, packet()));
    session.vehicle(VehicleAudioEvent::Focus(VehicleFocus::Gain));
    assert_eq!(session.effects(), []);
    report(&mut session, &capture, true);
    assert_eq!(
        session.effects(),
        [
            Effect::Vehicle(VehicleAudioCommand::RequestFocus),
            Effect::Vehicle(VehicleAudioCommand::Start(vehicle_format()))
        ]
    );
}

#[test]
fn a_reported_capture_plays_from_its_activation_and_skips_what_came_before() {
    let mut session = Session::new(CREDIT);
    let mut capture = reported(&mut session);
    write(&mut capture.writer, tone(FULL_LEVEL, packet()));
    report(&mut session, &capture, true);
    write(&mut capture.writer, pattern(0, 2 * packet()));
    session.vehicle(VehicleAudioEvent::Focus(VehicleFocus::Gain));
    assert_eq!(frames(&session.slot()).concat(), pattern(0, 2 * packet()));
}

#[test]
fn a_reported_capture_keeps_the_audio_of_its_activation_while_the_vehicle_grants_the_focus() {
    let mut session = Session::new(CREDIT);
    let mut capture = reported(&mut session);
    report(&mut session, &capture, true);
    let written = pattern(0, 8 * packet());
    for bytes in written.chunks(chunk(packet()).get()) {
        write(&mut capture.writer, bytes.to_vec());
    }
    session.vehicle(VehicleAudioEvent::Focus(VehicleFocus::Gain));
    let mut played = Vec::new();
    while played.len() < written.len() {
        let sent = frames(&session.slot()).concat();
        assert!(!sent.is_empty(), "the vehicle hears the start of the audio");
        played.extend(sent);
    }
    assert_eq!(played, written);
    assert_eq!(session.audio.take_dropped(), []);
}

#[test]
fn an_idle_report_plays_the_tail_and_then_gives_the_focus_back() {
    let mut session = Session::new(CREDIT);
    let mut capture = active(&mut session);
    write(&mut capture.writer, tone(FULL_LEVEL, packet()));
    report(&mut session, &capture, false);
    write(&mut capture.writer, tone(FULL_LEVEL / 2, 3 * packet()));
    let mut effects = Vec::new();
    for _ in 0..4 {
        effects.extend(session.slot());
    }
    let heard = [
        tone(FULL_LEVEL, packet()),
        tone(FULL_LEVEL / 2, vehicle_format().pcm().bytes_in(tail())),
    ]
    .concat();
    assert_eq!(frames(&effects).concat(), heard);
    assert_eq!(
        decisions(effects),
        [
            Effect::Vehicle(VehicleAudioCommand::Stop),
            Effect::Vehicle(VehicleAudioCommand::ReleaseFocus)
        ]
    );
}

#[test]
fn an_active_report_during_the_tail_keeps_the_capture_playing() {
    let mut session = Session::new(CREDIT);
    let mut capture = active(&mut session);
    write(&mut capture.writer, tone(0, packet()));
    report(&mut session, &capture, false);
    report(&mut session, &capture, true);
    let written = [tone(0, packet()), tone(FULL_LEVEL, 4 * packet())].concat();
    write(&mut capture.writer, tone(FULL_LEVEL, 4 * packet()));
    let mut effects = Vec::new();
    while frames(&effects).concat().len() < written.len() {
        let slot = session.slot();
        assert!(
            !frames(&slot).is_empty(),
            "the vehicle hears the whole capture"
        );
        effects.extend(slot);
    }
    assert_eq!(decisions(effects.clone()), []);
    assert_eq!(frames(&effects).concat(), written);
}

#[test]
fn a_capture_active_again_after_its_tail_plays_from_the_new_activation() {
    let mut session = Session::new(CREDIT);
    let mut capture = active(&mut session);
    report(&mut session, &capture, false);
    write(&mut capture.writer, tone(0, 3 * packet()));
    let mut effects = Vec::new();
    for _ in 0..3 {
        effects.extend(session.slot());
    }
    assert!(decisions(effects).contains(&Effect::Vehicle(VehicleAudioCommand::ReleaseFocus)));
    write(&mut capture.writer, tone(0, 2 * packet()));
    report(&mut session, &capture, true);
    write(&mut capture.writer, tone(FULL_LEVEL, 2 * packet()));
    session.vehicle(VehicleAudioEvent::Focus(VehicleFocus::Gain));
    assert_eq!(
        decisions(session.effects()),
        [
            Effect::Vehicle(VehicleAudioCommand::RequestFocus),
            Effect::Vehicle(VehicleAudioCommand::Start(vehicle_format()))
        ]
    );
    assert_eq!(level(&session.slot()), FULL_LEVEL);
}

#[test]
fn a_continuous_capture_ignores_activity_reports() {
    let mut session = Session::new(CREDIT);
    let Ok(mut capture) = session.audio.capture(
        vehicle_format().pcm(),
        chunk(2 * packet()),
        CaptureActivity::Continuous,
        session.now,
    ) else {
        panic!("the capture opens");
    };
    session.vehicle(VehicleAudioEvent::Focus(VehicleFocus::Gain));
    assert_eq!(
        session.effects(),
        [
            Effect::Vehicle(VehicleAudioCommand::RequestFocus),
            Effect::Vehicle(VehicleAudioCommand::Start(vehicle_format()))
        ]
    );
    report(&mut session, &capture, false);
    write(&mut capture.writer, tone(FULL_LEVEL, 2 * packet()));
    assert_eq!(level(&session.slot()), FULL_LEVEL);
}
