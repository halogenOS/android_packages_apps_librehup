// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeSet;
use std::f64::consts::FRAC_PI_2;

use super::vehicle_formats::{
    accepting, podcast, sent_bytes, source, start, starts, switching_vehicle, vehicle,
};
use super::{
    APP, CREDIT, FULL_LEVEL, HOLD_FRAMES, NO_FRAME, NOTHING, OTHER, Player, ROUNDING, Session,
    decisions, dithered_around, frames, near, packet, rising, song, vehicle_format,
};
use crate::test_support::{at, stereo, tone};
use crate::{
    AudioCall, Count, Effect, MixLayer, SampleEncoding, StreamCall, VehicleAudioCommand,
    VehicleAudioEvent, VehicleEncoding, VehicleFocus,
};

const CROSSFADE_FRAMES: usize = 12_000;

fn left(effects: &[Effect]) -> Vec<i32> {
    frames(effects)
        .concat()
        .as_chunks::<4>()
        .0
        .iter()
        .map(|frame| i32::from(i16::from_le_bytes([frame[0], frame[1]])))
        .collect()
}

fn left_of_24_bit(effects: &[Effect]) -> Vec<f64> {
    frames(effects)
        .concat()
        .as_chunks::<6>()
        .0
        .iter()
        .map(|frame| f64::from(i32::from_le_bytes([0, frame[0], frame[1], frame[2]])) / 65_536.0)
        .collect()
}

fn largest_step(samples: &[i32]) -> i32 {
    samples
        .windows(2)
        .map(|pair| (pair[1] - pair[0]).abs())
        .max()
        .unwrap_or(0)
}

fn falling(level: i16, frame: usize, of: usize) -> f64 {
    rising(level, of - frame.min(of), of)
}

fn ramp_slope(level: i16, of: usize) -> f64 {
    f64::from(level).abs() * FRAC_PI_2 / f64::from(u32::try_from(of).unwrap_or(u32::MAX))
}

fn moves_no_further_than(samples: &[i32], slope: f64) -> bool {
    f64::from(largest_step(samples)) <= slope + f64::from(2 * ROUNDING)
}

fn two_apps() -> Session {
    let mut session = Session::new(CREDIT);
    session
        .audio
        .follow(&BTreeSet::from([APP, OTHER]), session.now);
    assert_eq!(
        session.effects(),
        [Effect::App(OTHER, AudioCall::Offer(vehicle_format()))]
    );
    session
}

fn song_at_full_level(session: &mut Session) -> Player {
    let mut song = session.open(APP, song(), MixLayer::Foreground);
    song.writer.write(&tone(FULL_LEVEL, 2 * packet()));
    session.call(&song, StreamCall::Play);
    session.vehicle(VehicleAudioEvent::Focus(VehicleFocus::Gain));
    assert_eq!(
        frames(&session.slot()),
        [tone(FULL_LEVEL, packet()), tone(FULL_LEVEL, packet())]
    );
    song
}

#[test]
fn a_newer_stream_of_another_app_crosses_over_from_the_playing_one_in_250_ms() {
    let mut session = two_apps();
    let mut song = song_at_full_level(&mut session);
    let mut podcast = session.open(OTHER, super::song(), MixLayer::Foreground);
    podcast.writer.write(&tone(-FULL_LEVEL, packet()));
    session.call(&podcast, StreamCall::Play);
    assert_eq!(
        session.effects(),
        [Effect::App(APP, AudioCall::Focus(VehicleFocus::Lost))]
    );

    let mut crossing = vec![i32::from(FULL_LEVEL)];
    let mut slots = 0;
    while crossing.len() <= CROSSFADE_FRAMES {
        song.writer.write(&tone(FULL_LEVEL, packet()));
        let sent = session.slot();
        assert_eq!(decisions(sent.clone()), NOTHING);
        crossing.extend(left(&sent));
        assert!(song.played().advancing, "the song plays while it fades");
        podcast.writer.write(&tone(-FULL_LEVEL, packet()));
        slots += 1;
    }
    let packet_frames = usize::try_from(vehicle_format().pcm().packet_frames())
        .unwrap_or_else(|_| panic!("a packet fits in memory"));
    assert_eq!(slots, CROSSFADE_FRAMES.div_ceil(packet_frames));
    for (frame, sample) in crossing.iter().enumerate().take(CROSSFADE_FRAMES + 1) {
        let both = falling(FULL_LEVEL, frame, CROSSFADE_FRAMES)
            + rising(-FULL_LEVEL, frame, CROSSFADE_FRAMES);
        assert!(near(*sample, both), "frame {frame}: {sample} for {both}");
    }
    assert!(
        crossing[CROSSFADE_FRAMES + 1..]
            .iter()
            .all(|sample| near(*sample, f64::from(-FULL_LEVEL)))
    );
    let both_ramps = 2.0 * ramp_slope(FULL_LEVEL, CROSSFADE_FRAMES);
    assert!(moves_no_further_than(&crossing, both_ramps), "{crossing:?}");

    let mut alone = Vec::new();
    for _ in 0..3 {
        podcast.writer.write(&tone(-FULL_LEVEL, packet()));
        let sent = session.slot();
        assert_eq!(decisions(sent.clone()), NOTHING);
        alone.push(frames(&sent).concat());
    }
    assert_eq!(alone, vec![tone(-FULL_LEVEL, packet()); 3]);
    let stopped = song.played();
    assert!(!stopped.advancing);
    assert_eq!(song.writer.ring().read(), Some(stopped.position));
}

#[test]
fn a_crossing_source_that_takes_its_place_back_turns_around_from_the_level_it_reached() {
    let mut session = two_apps();
    let mut song = song_at_full_level(&mut session);
    let mut podcast = session.open(OTHER, super::song(), MixLayer::Foreground);
    podcast.writer.write(&tone(FULL_LEVEL, packet()));
    session.call(&podcast, StreamCall::Play);
    let mut sent = vec![i32::from(FULL_LEVEL)];
    for _ in 0..3 {
        song.writer.write(&tone(FULL_LEVEL, packet()));
        podcast.writer.write(&tone(FULL_LEVEL, packet()));
        sent.extend(left(&session.slot()));
    }
    session.call(&song, StreamCall::Play);
    assert_eq!(
        session.effects(),
        [
            Effect::App(OTHER, AudioCall::Focus(VehicleFocus::Lost)),
            Effect::App(APP, AudioCall::Focus(VehicleFocus::Gain))
        ]
    );
    let back = (0..30).find_map(|_| {
        song.writer.write(&tone(FULL_LEVEL, packet()));
        podcast.writer.write(&tone(FULL_LEVEL, packet()));
        let slot = session.slot();
        sent.extend(left(&slot));
        (frames(&slot).concat() == tone(FULL_LEVEL, packet())).then_some(())
    });
    assert_eq!(
        back,
        Some(()),
        "the song comes back to its untouched samples"
    );
    let both_ramps = 2.0 * ramp_slope(FULL_LEVEL, CROSSFADE_FRAMES);
    assert!(moves_no_further_than(&sent, both_ramps), "{sent:?}");
    song.writer.write(&tone(FULL_LEVEL, packet()));
    assert_eq!(frames(&session.slot()), [tone(FULL_LEVEL, packet())]);
    assert!(!podcast.played().advancing);
}

#[test]
fn a_pause_fades_the_song_out_in_5_ms_and_a_resume_fades_it_back_in() {
    let mut session = Session::new(CREDIT);
    let mut song = song_at_full_level(&mut session);
    song.writer.write(&tone(FULL_LEVEL, packet()));
    session.call(&song, StreamCall::Pause);
    assert_eq!(session.effects(), NOTHING);

    let falling_packet = session.slot();
    assert_eq!(decisions(falling_packet.clone()), NOTHING);
    let mut sent = vec![i32::from(FULL_LEVEL)];
    sent.extend(left(&falling_packet));
    for (frame, sample) in sent.iter().enumerate() {
        let held = falling(FULL_LEVEL, frame, HOLD_FRAMES);
        assert!(near(*sample, held), "frame {frame}: {sample} for {held}");
    }
    assert_eq!(decisions(session.slot()), NOTHING);
    assert_eq!(
        decisions(session.slot()),
        [Effect::Vehicle(VehicleAudioCommand::Stop)]
    );
    let paused = song.played();
    assert_eq!(
        (paused.position, paused.advancing),
        (at(3 * packet()), false)
    );

    song.writer.write(&tone(FULL_LEVEL, 2 * packet()));
    session.call(&song, StreamCall::Play);
    assert_eq!(
        session.effects(),
        [Effect::Vehicle(
            VehicleAudioCommand::Start(vehicle_format())
        )]
    );
    let resumed = session.slot();
    let rise = left(&resumed);
    let first_packet_frames = frames(&resumed)[0].len() / 4;
    for (frame, sample) in rise.iter().enumerate().take(first_packet_frames) {
        let released = rising(FULL_LEVEL, frame + 1, HOLD_FRAMES);
        assert!(
            near(*sample, released),
            "frame {frame}: {sample} for {released}"
        );
    }
    assert_eq!(frames(&resumed)[1], tone(FULL_LEVEL, packet()));
    sent.push(0);
    sent.extend(rise);
    let hold_ramp = ramp_slope(FULL_LEVEL, HOLD_FRAMES);
    assert!(moves_no_further_than(&sent, hold_ramp), "{sent:?}");
}

#[test]
fn a_pause_with_no_audio_left_to_fade_stops_the_vehicle_once_it_played_the_sent_packets() {
    let mut session = Session::new(CREDIT);
    let mut song = song_at_full_level(&mut session);
    session.call(&song, StreamCall::Pause);
    assert_eq!(session.effects(), NOTHING);
    let mut decided = Vec::new();
    for _ in 0..2 {
        let sent = session.slot();
        assert_eq!(frames(&sent), NO_FRAME);
        decided.extend(decisions(sent));
    }
    assert_eq!(decided, [Effect::Vehicle(VehicleAudioCommand::Stop)]);
    let paused = song.played();
    assert_eq!(
        (paused.position, paused.advancing, paused.underruns),
        (at(2 * packet()), false, Count::ZERO)
    );

    song.writer.write(&tone(FULL_LEVEL, 2 * packet()));
    session.call(&song, StreamCall::Play);
    assert_eq!(
        session.effects(),
        [Effect::Vehicle(
            VehicleAudioCommand::Start(vehicle_format())
        )]
    );
    let resumed = session.slot();
    let rise = left(&resumed);
    for (frame, sample) in rise.iter().enumerate().take(HOLD_FRAMES) {
        let released = rising(FULL_LEVEL, frame + 1, HOLD_FRAMES);
        assert!(
            near(*sample, released),
            "frame {frame}: {sample} for {released}"
        );
    }
    assert_eq!(frames(&resumed)[1], tone(FULL_LEVEL, packet()));
    let mut sent = vec![0];
    sent.extend(rise);
    let hold_ramp = ramp_slope(FULL_LEVEL, HOLD_FRAMES);
    assert!(moves_no_further_than(&sent, hold_ramp), "{sent:?}");
}

#[test]
fn a_pause_undone_before_the_song_reached_silence_plays_on_without_a_stop() {
    let mut session = Session::new(CREDIT);
    let mut song = song_at_full_level(&mut session);
    session.call(&song, StreamCall::Pause);
    session.call(&song, StreamCall::Play);
    assert_eq!(session.effects(), NOTHING);
    song.writer.write(&tone(FULL_LEVEL, packet()));
    let sent = session.slot();
    assert_eq!(decisions(sent.clone()), NOTHING);
    assert!(dithered_around(&sent, FULL_LEVEL));
    song.writer.write(&tone(FULL_LEVEL, packet()));
    assert_eq!(frames(&session.slot()), [tone(FULL_LEVEL, packet())]);
}

#[test]
fn a_vehicle_format_switch_amid_a_crossfade_fades_each_frame_once() {
    let mut session = accepting(switching_vehicle());
    let studio = source(48_000, SampleEncoding::Pcm24Packed, stereo());
    let silence = |bytes: u64| vec![0; usize::try_from(bytes).unwrap_or_else(|_| panic!())];
    let mut quiet = session.open(APP, studio, MixLayer::Foreground);
    quiet.writer.write(&silence(4 * sent_bytes(studio)));
    let wide = vehicle(48_000, VehicleEncoding::Pcm24Packed);
    assert!(starts(&mut session, &quiet).contains(&start(wide)));
    let alone = left_of_24_bit(&session.slot());
    assert!(!alone.is_empty() && alone.iter().all(|sample| *sample == 0.0));

    let mut voice = session.open(OTHER, podcast(), MixLayer::Foreground);
    let voice_packet = sent_bytes(podcast());
    voice.writer.write(&tone(-FULL_LEVEL, voice_packet));
    session.call(&voice, StreamCall::Play);
    let crossing_in = decisions(session.effects());
    assert!(
        !crossing_in
            .iter()
            .any(|effect| matches!(effect, Effect::Vehicle(_)))
    );
    let mut wide_frames = Vec::new();
    for _ in 0..4 {
        voice.writer.write(&tone(-FULL_LEVEL, voice_packet));
        wide_frames.extend(left_of_24_bit(&session.slot()));
    }
    session.vehicle(VehicleAudioEvent::Focus(VehicleFocus::Transient));
    assert!(decisions(session.effects()).contains(&Effect::Vehicle(VehicleAudioCommand::Stop)));
    let narrow = vehicle(48_000, VehicleEncoding::Pcm16);
    let heard = usize::try_from(voice.played().position.bytes() / narrow.pcm().frame_bytes())
        .unwrap_or_else(|_| panic!("a count of frames"));
    assert!(
        heard < wide_frames.len(),
        "the vehicle gives packets of the crossfade back"
    );

    session.vehicle(VehicleAudioEvent::Focus(VehicleFocus::Gain));
    assert!(decisions(session.effects()).contains(&start(narrow)));
    let mut crossing: Vec<f64> = wide_frames[..heard].to_vec();
    while crossing.len() <= CROSSFADE_FRAMES {
        voice.writer.write(&tone(-FULL_LEVEL, voice_packet));
        crossing.extend(left(&session.slot()).into_iter().map(f64::from));
    }
    for (frame, sample) in crossing.iter().enumerate() {
        let rise = rising(-FULL_LEVEL, frame + 1, CROSSFADE_FRAMES);
        assert!(near(*sample, rise), "frame {frame}: {sample} for {rise}");
    }
}

#[test]
fn a_source_back_after_a_transient_loss_turns_around_from_the_level_it_gave_back() {
    let mut session = two_apps();
    let mut song = song_at_full_level(&mut session);
    let mut silent_podcast = session.open(OTHER, super::song(), MixLayer::Foreground);
    silent_podcast.writer.write(&tone(0, packet()));
    session.call(&silent_podcast, StreamCall::Play);
    assert_eq!(
        session.effects(),
        [Effect::App(APP, AudioCall::Focus(VehicleFocus::Lost))]
    );
    for _ in 0..3 {
        song.writer.write(&tone(FULL_LEVEL, packet()));
        silent_podcast.writer.write(&tone(0, packet()));
        assert_eq!(decisions(session.slot()), NOTHING);
    }
    session.vehicle(VehicleAudioEvent::Focus(VehicleFocus::Transient));
    assert!(decisions(session.effects()).contains(&Effect::Vehicle(VehicleAudioCommand::Stop)));
    session.vehicle(VehicleAudioEvent::Focus(VehicleFocus::Gain));
    assert!(
        decisions(session.effects()).contains(&Effect::Vehicle(VehicleAudioCommand::Start(
            vehicle_format()
        )))
    );
    for _ in 0..2 {
        silent_podcast.writer.write(&tone(0, packet()));
        assert!(
            left(&session.slot())
                .iter()
                .all(|sample| near(*sample, 0.0))
        );
    }

    session.call(&song, StreamCall::Play);
    assert_eq!(
        session.effects(),
        [
            Effect::App(OTHER, AudioCall::Focus(VehicleFocus::Lost)),
            Effect::App(APP, AudioCall::Focus(VehicleFocus::Gain))
        ]
    );
    let both_ramps = 2.0 * ramp_slope(FULL_LEVEL, CROSSFADE_FRAMES);
    let mut sent = Vec::new();
    let back = (0..30).find_map(|_| {
        song.writer.write(&tone(FULL_LEVEL, packet()));
        silent_podcast.writer.write(&tone(0, packet()));
        let slot = session.slot();
        sent.extend(left(&slot));
        assert!(moves_no_further_than(&sent, both_ramps), "{sent:?}");
        (frames(&slot).concat() == tone(FULL_LEVEL, packet())).then_some(())
    });
    assert_eq!(
        back,
        Some(()),
        "the song comes back to its untouched samples"
    );
    assert!(
        sent.first()
            .is_some_and(|sample| *sample > i32::from(FULL_LEVEL) / 2),
        "the vehicle gets the faded packets it gave back first"
    );
}
