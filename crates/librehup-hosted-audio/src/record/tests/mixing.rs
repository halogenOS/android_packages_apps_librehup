// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeSet;

use super::{
    APP, CREDIT, FULL_LEVEL, NOTHING, OTHER, Player, Session, decisions, frames, last_level, level,
    lowered_under_a_foreground_at_full_level, packet, song,
};
use crate::test_support::{at, tone};
use crate::{AudioCall, Effect, MixLayer, StreamCall, VehicleAudioEvent, VehicleFocus};

fn two_apps() -> Session {
    let mut session = Session::new(CREDIT);
    session
        .audio
        .follow(&BTreeSet::from([APP, OTHER]), session.now);
    let _offered_to_the_podcast_app = session.effects();
    session
}

fn slot_with_music(session: &mut Session, music: &mut Player) -> Vec<Effect> {
    music.writer.write(&tone(FULL_LEVEL, packet()));
    session.slot()
}

#[test]
fn a_background_stream_plays_lowered_under_a_foreground_stream_and_rises_back_after_it() {
    let mut session = two_apps();
    let mut music = session.open(APP, song(), MixLayer::Background);
    music.writer.write(&tone(FULL_LEVEL, 3 * packet()));
    session.call(&music, StreamCall::Play);
    session.vehicle(VehicleAudioEvent::Focus(VehicleFocus::Gain));
    assert_eq!(level(&session.slot()), FULL_LEVEL);

    let mut podcast = session.open(OTHER, song(), MixLayer::Foreground);
    podcast.writer.write(&tone(FULL_LEVEL, 3 * packet()));
    session.call(&podcast, StreamCall::Play);
    assert_eq!(
        session.effects(),
        [Effect::App(APP, AudioCall::Focus(VehicleFocus::Duck))]
    );
    let lowered = last_level(&slot_with_music(&mut session, &mut music));
    assert!(
        lowered_under_a_foreground_at_full_level(lowered),
        "{lowered}"
    );
    assert!(music.played().advancing);

    session.call(&podcast, StreamCall::End(Ok(at(podcast.writer.position()))));
    let mut drained = Vec::new();
    for _ in 0..4 {
        drained.extend(slot_with_music(&mut session, &mut music));
    }
    assert_eq!(
        decisions(drained),
        [Effect::App(APP, AudioCall::Focus(VehicleFocus::Gain))]
    );
    let mut rising = Vec::new();
    let slots = (0..1_000)
        .position(|_| {
            let sent = slot_with_music(&mut session, &mut music);
            rising.push(last_level(&sent));
            single_level_frames(&sent) && level(&sent) == FULL_LEVEL
        })
        .unwrap_or_else(|| panic!("the music comes back to its level"));
    assert!(rising.is_sorted_by(|earlier, later| *later >= earlier - 2));
    assert!((100..200).contains(&slots), "{slots}");
    assert!(music.played().advancing);
}

#[test]
fn a_foreground_stream_plays_on_at_full_level_while_a_background_stream_comes_and_goes() {
    let mut session = two_apps();
    let mut podcast = session.open(OTHER, song(), MixLayer::Foreground);
    podcast.writer.write(&tone(FULL_LEVEL, 3 * packet()));
    session.call(&podcast, StreamCall::Play);
    session.vehicle(VehicleAudioEvent::Focus(VehicleFocus::Gain));
    let _podcast_alone = session.slot();
    let mut music = session.open(APP, song(), MixLayer::Background);
    music.writer.write(&tone(FULL_LEVEL, 3 * packet()));
    session.call(&music, StreamCall::Play);
    assert_eq!(
        session.effects(),
        [Effect::App(APP, AudioCall::Focus(VehicleFocus::Duck))]
    );
    let mixed = last_level(&session.slot());
    assert!(lowered_under_a_foreground_at_full_level(mixed), "{mixed}");
    assert!(podcast.played().advancing);
    let _music_alone = session.slot();
    assert!(music.played().advancing);

    session.call(&music, StreamCall::Pause);
    assert_eq!(session.effects(), NOTHING);
    let mut decided = Vec::new();
    let alone = (0..3).find_map(|_| {
        podcast.writer.write(&tone(FULL_LEVEL, packet()));
        let sent = session.slot();
        decided.extend(decisions(sent.clone()));
        (frames(&sent) == [tone(FULL_LEVEL, packet())]).then_some(())
    });
    assert_eq!(
        alone,
        Some(()),
        "the podcast plays alone once the music faded out"
    );
    assert_eq!(decided, NOTHING);
}

fn single_level_frames(effects: &[Effect]) -> bool {
    let sent = super::frames(effects).concat();
    sent.as_chunks::<2>()
        .0
        .windows(2)
        .all(|pair| pair[0] == pair[1])
}
