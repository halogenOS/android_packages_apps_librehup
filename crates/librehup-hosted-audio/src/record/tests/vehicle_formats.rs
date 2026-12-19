// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeSet;
use std::time::Duration;

use librehup_audio_convert::VehicleFormatConverter;

use super::{
    APP, CREDIT, FULL_LEVEL, NO_RING, OTHER, Player, Session, decisions, frames, last_level, rings,
    slot_length, timestamps,
};
use crate::test_support::{layout, pattern, stereo, tone};
use crate::{
    ChannelLayout, Effect, MixLayer, PcmFormat, SampleEncoding, SentFormat, StreamCall,
    VehicleAudioCommand, VehicleAudioEvent, VehicleChannels, VehicleEncoding, VehicleFocus,
    VehicleFormat, VehicleFormats,
};

pub(super) type Converting = Session<VehicleFormatConverter>;

pub(super) fn vehicle(rate: u32, encoding: VehicleEncoding) -> VehicleFormat {
    VehicleFormat::new(rate, encoding, VehicleChannels::Stereo)
        .unwrap_or_else(|_| panic!("the vehicle plays {rate} Hz"))
}

pub(super) fn source(rate: u32, encoding: SampleEncoding, channels: ChannelLayout) -> SentFormat {
    let format = PcmFormat::new(rate, encoding, channels)
        .unwrap_or_else(|_| panic!("librehup plays {rate} Hz"));
    format.into()
}

pub(super) fn switching_vehicle() -> VehicleFormats {
    VehicleFormats::new([
        vehicle(44_100, VehicleEncoding::Pcm16),
        vehicle(48_000, VehicleEncoding::Pcm16),
        vehicle(48_000, VehicleEncoding::Pcm24Packed),
        vehicle(88_200, VehicleEncoding::Pcm24Packed),
    ])
    .unwrap_or_else(|| panic!("the vehicle accepts formats"))
}

pub(super) fn podcast() -> SentFormat {
    source(48_000, SampleEncoding::Pcm16, stereo())
}

fn hi_res_music() -> SentFormat {
    source(96_000, SampleEncoding::Pcm24Packed, stereo())
}

fn maps_voice() -> SentFormat {
    source(24_000, SampleEncoding::Pcm16, layout(1))
}

pub(super) fn accepting(formats: VehicleFormats) -> Converting {
    let mut session = Converting::accepting(formats, CREDIT).session;
    session
        .audio
        .follow(&BTreeSet::from([APP, OTHER]), session.now);
    let _offered_to_the_other_app = session.effects();
    session
}

pub(super) fn sent_bytes(format: SentFormat) -> u64 {
    PcmFormat::try_from(format)
        .unwrap_or_else(|_| panic!("librehup plays the source"))
        .packet_bytes()
}

pub(super) fn starts(session: &mut Converting, player: &Player) -> Vec<Effect> {
    session.call(player, StreamCall::Play);
    session.vehicle(VehicleAudioEvent::Focus(VehicleFocus::Gain));
    decisions(session.effects())
}

pub(super) fn start(format: VehicleFormat) -> Effect {
    Effect::Vehicle(VehicleAudioCommand::Start(format))
}

#[test]
fn a_source_in_a_format_that_the_vehicle_accepts_reaches_the_vehicle_bit_exact() {
    for rate in [44_100, 48_000, 88_200, 96_000, 192_000] {
        for encoding in [VehicleEncoding::Pcm16, VehicleEncoding::Pcm24Packed] {
            let accepted = vehicle(rate, encoding);
            let formats = VehicleFormats::new([vehicle(48_000, VehicleEncoding::Pcm16), accepted])
                .unwrap_or_else(|| panic!("the vehicle accepts formats"));
            let mut session = accepting(formats);
            let mut player = session.open(APP, accepted.pcm().into(), MixLayer::Foreground);
            let packet = accepted.pcm().packet_bytes();
            player.writer.write_pattern(2 * packet);
            let started = starts(&mut session, &player);
            assert!(started.contains(&start(accepted)), "{rate} Hz {encoding:?}");
            assert_eq!(
                frames(&session.slot()),
                [pattern(0, packet), pattern(packet, packet)],
                "{rate} Hz {encoding:?}"
            );
        }
    }
}

#[test]
fn a_switching_vehicle_starts_in_the_cleanest_format_for_each_source_of_the_draft() {
    for (played, expected) in [
        (podcast(), vehicle(48_000, VehicleEncoding::Pcm16)),
        (
            source(44_100, SampleEncoding::Float, stereo()),
            vehicle(48_000, VehicleEncoding::Pcm24Packed),
        ),
        (
            hi_res_music(),
            vehicle(88_200, VehicleEncoding::Pcm24Packed),
        ),
        (
            source(48_000, SampleEncoding::Pcm32, stereo()),
            vehicle(48_000, VehicleEncoding::Pcm24Packed),
        ),
        (maps_voice(), vehicle(44_100, VehicleEncoding::Pcm16)),
    ] {
        let mut session = accepting(switching_vehicle());
        let mut player = session.open(APP, played, MixLayer::Foreground);
        player.writer.write_pattern(2 * sent_bytes(played));
        assert!(starts(&mut session, &player).contains(&start(expected)));
        let sent = frames(&session.slot());
        let packet = expected.pcm().packet_bytes();
        assert!(
            sent.iter()
                .all(|frame| u64::try_from(frame.len()) == Ok(packet))
        );
    }
}

#[test]
fn a_lower_source_that_joins_plays_in_the_running_format() {
    let mut session = accepting(switching_vehicle());
    let mut music = session.open(APP, podcast(), MixLayer::Background);
    music.writer.write_pattern(3 * sent_bytes(podcast()));
    let _started = starts(&mut session, &music);
    let _music_alone = session.slot();
    let mut maps = session.open(OTHER, maps_voice(), MixLayer::Foreground);
    maps.writer.write_pattern(2 * sent_bytes(maps_voice()));
    session.call(&maps, StreamCall::Play);
    let joined = session.effects();
    assert!(!joined.contains(&Effect::Vehicle(VehicleAudioCommand::Stop)));
    let packet = vehicle(48_000, VehicleEncoding::Pcm16).pcm().packet_bytes();
    let mixed = frames(&session.slot());
    assert!(
        mixed
            .iter()
            .all(|frame| u64::try_from(frame.len()) == Ok(packet))
    );
}

#[test]
fn a_higher_source_that_joins_restarts_the_vehicle_once_it_returned_every_packet() {
    let mut session = accepting(switching_vehicle());
    let mut music = session.open(APP, podcast(), MixLayer::Background);
    music.writer.write_pattern(4 * sent_bytes(podcast()));
    assert!(starts(&mut session, &music).contains(&start(vehicle(48_000, VehicleEncoding::Pcm16))));
    let sent = frames(&session.advance()).len();
    let mut hi_res = session.open(OTHER, hi_res_music(), MixLayer::Foreground);
    hi_res.writer.write_pattern(2 * sent_bytes(hi_res_music()));
    session.call(&hi_res, StreamCall::Play);
    let draining = decisions(session.effects());
    assert!(!draining.contains(&Effect::Vehicle(VehicleAudioCommand::Stop)));
    assert_eq!(session.audio.deadline(), None);
    let returned = u32::try_from(sent).unwrap_or_else(|_| panic!("a count of packets"));
    session.vehicle(VehicleAudioEvent::CreditReturned(returned));
    let restarted = decisions(session.effects());
    assert_eq!(
        restarted,
        [
            Effect::Vehicle(VehicleAudioCommand::Stop),
            start(vehicle(88_200, VehicleEncoding::Pcm24Packed))
        ]
    );
    let packet = vehicle(88_200, VehicleEncoding::Pcm24Packed)
        .pcm()
        .packet_bytes();
    let mixed = frames(&session.slot());
    assert_ne!(mixed, Vec::<Vec<u8>>::new());
    assert!(
        mixed
            .iter()
            .all(|frame| u64::try_from(frame.len()) == Ok(packet))
    );
}

#[test]
fn after_silence_the_next_source_picks_the_format_again() {
    let mut session = accepting(switching_vehicle());
    let mut hi_res = session.open(APP, hi_res_music(), MixLayer::Foreground);
    hi_res.writer.write_pattern(2 * sent_bytes(hi_res_music()));
    assert!(
        starts(&mut session, &hi_res)
            .contains(&start(vehicle(88_200, VehicleEncoding::Pcm24Packed)))
    );
    let _hi_res_plays = session.slot();
    session.call(&hi_res, StreamCall::Close);
    assert!(
        session
            .effects()
            .contains(&Effect::Vehicle(VehicleAudioCommand::Stop))
    );
    let mut podcast_player = session.open(APP, podcast(), MixLayer::Foreground);
    let packet = sent_bytes(podcast());
    podcast_player.writer.write_pattern(2 * packet);
    assert!(
        starts(&mut session, &podcast_player)
            .contains(&start(vehicle(48_000, VehicleEncoding::Pcm16)))
    );
    assert_eq!(
        frames(&session.slot()),
        [pattern(0, packet), pattern(packet, packet)]
    );
}

#[test]
fn samples_stay_untouched_while_one_source_plays_alone_and_again_once_the_mix_rests() {
    let mut session = accepting(switching_vehicle());
    let packet = sent_bytes(podcast());
    let mut music = session.open(APP, podcast(), MixLayer::Background);
    music.writer.write(&tone(FULL_LEVEL, 2 * packet));
    let _started = starts(&mut session, &music);
    assert_eq!(
        frames(&session.slot()).concat(),
        tone(FULL_LEVEL, 2 * packet)
    );

    let mut maps = session.open(OTHER, maps_voice(), MixLayer::Foreground);
    let maps_bytes = sent_bytes(maps_voice());
    maps.writer.write(&tone(FULL_LEVEL, 3 * maps_bytes));
    session.call(&maps, StreamCall::Play);
    session.call(&maps, StreamCall::End(Ok(super::at(3 * maps_bytes))));
    music.writer.write(&tone(FULL_LEVEL, packet));
    let mixed = frames(&session.slot()).concat();
    assert_ne!(mixed, tone(FULL_LEVEL, packet));

    let untouched_again = (0..1_000).position(|_| {
        music.writer.write(&tone(FULL_LEVEL, packet));
        frames(&session.slot()).concat() == tone(FULL_LEVEL, packet)
    });
    assert!(untouched_again.is_some(), "the music plays untouched again");
}

#[test]
fn audio_that_arrives_while_the_vehicle_drains_plays_in_the_new_format_where_the_sent_packets_end()
{
    let mut session = accepting(switching_vehicle());
    let packet = sent_bytes(podcast());
    let mut music = session.open(APP, podcast(), MixLayer::Background);
    music.writer.write_pattern(2 * packet);
    let _started = starts(&mut session, &music);
    let sent = frames(&session.advance()).len();
    let mut hi_res = session.open(OTHER, hi_res_music(), MixLayer::Foreground);
    hi_res.writer.write_pattern(2 * sent_bytes(hi_res_music()));
    session.call(&hi_res, StreamCall::Play);
    let _draining = session.effects();
    music.writer.write_pattern(2 * packet);

    let returned = u32::try_from(sent).unwrap_or_else(|_| panic!("a count of packets"));
    session.vehicle(VehicleAudioEvent::CreditReturned(returned));
    assert!(
        decisions(session.effects())
            .contains(&start(vehicle(88_200, VehicleEncoding::Pcm24Packed)))
    );
    let _restarted = session.slot();
    let sent = u64::try_from(sent).unwrap_or_else(|_| panic!("a count of packets"));
    assert_eq!(music.played().position, super::at(sent * packet));
}

fn start_draining_for_hi_res_music(session: &mut Converting) -> Player {
    let mut hi_res = session.open(OTHER, hi_res_music(), MixLayer::Foreground);
    hi_res.writer.write_pattern(2 * sent_bytes(hi_res_music()));
    session.call(&hi_res, StreamCall::Play);
    assert!(!restarts(&session.effects()));
    assert_eq!(session.audio.deadline(), None);
    hi_res
}

fn restarts(effects: &[Effect]) -> bool {
    effects.iter().any(|effect| {
        matches!(
            effect,
            Effect::Vehicle(VehicleAudioCommand::Stop | VehicleAudioCommand::Start(_))
        )
    })
}

#[test]
fn a_drain_cancelled_two_seconds_later_paces_from_the_cancel_and_keeps_the_duck() {
    let mut session = accepting(switching_vehicle());
    let packet = sent_bytes(podcast());
    let mut music = session.open(APP, podcast(), MixLayer::Background);
    music.writer.write(&tone(FULL_LEVEL, 3 * packet));
    let _started = starts(&mut session, &music);
    let _music_plays = session.slot();
    session.vehicle(VehicleAudioEvent::Focus(VehicleFocus::Duck));
    for _ in 0..50 {
        music.writer.write(&tone(FULL_LEVEL, packet));
        let _ducked = session.slot();
    }
    music.writer.write(&tone(FULL_LEVEL, packet));
    let _ducked_and_still_in_the_vehicle = session.advance();
    let hi_res = start_draining_for_hi_res_music(&mut session);

    session.now += Duration::from_secs(2);
    session.call(&hi_res, StreamCall::Pause);
    assert!(!restarts(&session.effects()));
    assert_eq!(session.audio.deadline(), Some(session.now));
    session.vehicle(VehicleAudioEvent::Focus(VehicleFocus::Gain));
    let _gain_told = session.effects();
    music.writer.write(&tone(FULL_LEVEL, 2 * packet));
    session.audio.advance(session.now);
    let resumed = session.effects();

    assert_eq!(
        timestamps(&resumed),
        [session.now, session.now + slot_length()]
    );
    assert_eq!(rings(&resumed), NO_RING);
    assert!(last_level(&resumed) < FULL_LEVEL, "the duck still rises");
    session.vehicle(VehicleAudioEvent::CreditReturned(2));
    music.writer.write(&tone(FULL_LEVEL, packet));
    let next = session.slot();
    assert_eq!(timestamps(&next), [session.now + slot_length()]);
    assert_eq!(rings(&next), NO_RING);
}

#[test]
fn a_drain_cancelled_while_the_vehicle_plays_the_packets_sent_ahead_paces_on_where_they_end() {
    let mut session = accepting(switching_vehicle());
    let packet = sent_bytes(podcast());
    let mut music = session.open(APP, podcast(), MixLayer::Background);
    music.writer.write_pattern(4 * packet);
    let _started = starts(&mut session, &music);
    let sent = timestamps(&session.advance());
    let hi_res = start_draining_for_hi_res_music(&mut session);
    session.call(&hi_res, StreamCall::Pause);
    assert!(!restarts(&session.effects()));

    let Some(&last) = sent.last() else {
        panic!("the vehicle got packets before the drain");
    };
    let sent_until = last + slot_length();
    assert_eq!(session.audio.deadline(), Some(sent_until));
    assert_eq!(
        frames(&session.advance()),
        [pattern(2 * packet, packet), pattern(3 * packet, packet)]
    );
    assert_eq!(session.now, sent_until);
}

fn stop_for_a_transient_loss_after_a_slot(session: &mut Converting, player: &Player) {
    let read = frames(&session.advance()).len();
    assert!(read > 0, "the vehicle got packets before it stopped");
    session.vehicle(VehicleAudioEvent::Focus(VehicleFocus::Transient));
    let _stopped = session.effects();
    assert_eq!(player.played().position, crate::Position::START);
}

fn start_hi_res_music(session: &mut Converting) {
    let mut hi_res = session.open(OTHER, hi_res_music(), MixLayer::Foreground);
    hi_res.writer.write_pattern(2 * sent_bytes(hi_res_music()));
    assert!(
        starts(session, &hi_res).contains(&start(vehicle(88_200, VehicleEncoding::Pcm24Packed)))
    );
    let _restarted = session.slot();
}

#[test]
fn untouched_packets_that_a_stopped_vehicle_gave_back_play_when_it_starts_in_another_format() {
    let mut session = accepting(switching_vehicle());
    let mut music = session.open(APP, podcast(), MixLayer::Background);
    music.writer.write_pattern(4 * sent_bytes(podcast()));
    let _started = starts(&mut session, &music);
    stop_for_a_transient_loss_after_a_slot(&mut session, &music);

    start_hi_res_music(&mut session);
    assert_eq!(music.played().position, crate::Position::START);
}

#[test]
fn converted_packets_that_a_stopped_vehicle_gave_back_play_when_it_starts_in_another_format() {
    let mut session = accepting(switching_vehicle());
    let read_before_the_stop = 2 * sent_bytes(maps_voice());
    let mut maps = session.open(APP, maps_voice(), MixLayer::Background);
    maps.writer.write_pattern(read_before_the_stop);
    assert!(starts(&mut session, &maps).contains(&start(vehicle(44_100, VehicleEncoding::Pcm16))));
    stop_for_a_transient_loss_after_a_slot(&mut session, &maps);
    maps.writer.write_pattern(read_before_the_stop);

    start_hi_res_music(&mut session);
    assert_eq!(maps.played().position, crate::Position::START);
}

#[test]
fn untouched_packets_that_a_stopped_vehicle_gave_back_play_also_after_the_app_changed_its_format() {
    let mut session = accepting(switching_vehicle());
    let packet = sent_bytes(podcast());
    let mut music = session.open(APP, podcast(), MixLayer::Background);
    music.writer.write_pattern(2 * packet);
    session.audio.change_format(
        music.stream,
        Ok(super::at(2 * packet)),
        maps_voice(),
        session.now,
    );
    let _started = starts(&mut session, &music);
    assert_eq!(frames(&session.advance()).len(), 2);
    let _reaches_the_format_change = session.advance();
    session.vehicle(VehicleAudioEvent::Focus(VehicleFocus::Transient));
    let _stopped = session.effects();
    music.writer.write_pattern(2 * sent_bytes(maps_voice()));

    start_hi_res_music(&mut session);
    assert_eq!(music.played().position, super::at(packet));
}
