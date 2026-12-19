// SPDX-License-Identifier: GPL-3.0-only
use super::{
    APP, NO_RING, Player, Session, frames, packet, playing, playing_from, rings, song, start_size,
};
use crate::test_support::{MemoryRing, at, byte_count, pattern};
use crate::{Effect, MixLayer, StreamCall, StreamEnd, StreamRing};

fn fallen_behind(run: usize, collects_rings: bool) -> (Session, Player, Vec<Effect>, Vec<u8>) {
    let (mut session, mut player, first) = playing_from(2 * packet(), collects_rings);
    let mut sent = frames(&first).concat();
    for _ in 0..run {
        player.writer.write_pattern(packet());
        sent.extend(frames(&session.slot()).concat());
    }
    for _ in 0..3 {
        sent.extend(frames(&session.slot()).concat());
    }
    player.writer.write_pattern(4 * packet());
    let caught_up = session.slot();
    sent.extend(frames(&caught_up).concat());
    (session, player, caught_up, sent)
}

#[test]
fn a_late_app_gets_a_ring_larger_by_what_the_vehicle_played_meanwhile() {
    let (mut session, mut player, caught_up, mut sent) = fallen_behind(5, true);
    assert_eq!(player.played().underruns.get(), 1);
    let [grown] = rings(&caught_up)[..] else {
        panic!("one ring follows");
    };
    assert_eq!(
        grown.bytes(),
        (start_size() + 3 * packet()).div_ceil(4096) * 4096
    );
    session.move_ring(&mut player, grown);
    for _ in 0..4 {
        player.writer.write_pattern(packet());
        sent.extend(frames(&session.slot()).concat());
    }
    assert_eq!(sent, pattern(0, byte_count(&sent)));
    let playing_from = byte_count(&sent) - 2 * packet();
    assert_eq!(player.played().position, at(playing_from));
    session.call(&player, StreamCall::Close);
    assert_eq!(session.open(APP, song(), MixLayer::Foreground).size, grown);
}

#[test]
fn an_app_on_time_longer_than_ever_gets_a_ring_smaller_by_the_room_it_never_used() {
    let run = 5;
    let (mut session, mut player, caught_up, mut sent) = fallen_behind(run, true);
    let [grown] = rings(&caught_up)[..] else {
        panic!("one ring follows");
    };
    session.move_ring(&mut player, grown);
    let least_queued = 12_288;
    let mut keep_up = |session: &mut Session, player: &mut Player| {
        player
            .writer
            .write_pattern(least_queued + packet() - player.writer.queued());
        let effects = session.slot();
        sent.extend(frames(&effects).concat());
        rings(&effects)
    };
    let mut slots = 0;
    let smaller = loop {
        slots += 1;
        assert!(slots <= 4 * run, "the ring shrinks");
        if let [size] = keep_up(&mut session, &mut player)[..] {
            break size;
        }
    };
    assert!(slots > run);
    assert_eq!(smaller.bytes(), start_size());
    session.move_ring(&mut player, smaller);
    for _ in 0..8 {
        assert_eq!(keep_up(&mut session, &mut player), NO_RING);
    }
    assert_eq!(sent, pattern(0, byte_count(&sent)));
}

#[test]
fn an_app_that_fills_its_ring_moves_into_a_smaller_one_at_once() {
    let (mut session, mut player, caught_up, mut sent) = fallen_behind(5, true);
    let [grown] = rings(&caught_up)[..] else {
        panic!("one ring follows");
    };
    session.move_ring(&mut player, grown);
    let mut fill_up = |session: &mut Session, player: &mut Player| {
        let room = player.writer.ring().capacity().get() - player.writer.queued();
        player.writer.write_pattern(room / packet() * packet());
        let effects = session.slot();
        sent.extend(frames(&effects).concat());
        rings(&effects)
    };
    let smaller = (0..100)
        .find_map(|_| match fill_up(&mut session, &mut player)[..] {
            [size] => Some(size),
            _ => None,
        })
        .unwrap_or_else(|| panic!("the ring shrinks"));
    assert!(smaller < grown);
    session.move_ring(&mut player, smaller);
    for _ in 0..8 {
        let _ring_unchanged = fill_up(&mut session, &mut player);
    }
    assert_eq!(player.writer.ring().ended(), None);
    assert_eq!(sent, pattern(0, byte_count(&sent)));
}

#[test]
fn a_stalled_app_gets_a_ring_at_most_twice_as_large() {
    let (mut session, mut player, _) = playing_from(2 * packet(), true);
    for _ in 0..1000 {
        assert_eq!(rings(&session.slot()), NO_RING);
    }
    player.writer.write_pattern(4 * packet());
    let [grown] = rings(&session.slot())[..] else {
        panic!("one ring follows");
    };
    assert_eq!(grown.bytes(), 2 * start_size());
}

#[test]
fn an_app_without_rings_keeps_its_first_ring() {
    let (mut session, mut player, caught_up, _) = fallen_behind(5, false);
    assert_eq!(rings(&caught_up), NO_RING);
    for _ in 0..20 {
        player.writer.write_pattern(packet());
        assert_eq!(rings(&session.slot()), NO_RING);
    }
}

#[test]
fn a_ring_for_a_stream_that_is_gone_ends_as_gone() {
    let (mut session, player) = playing();
    session.call(&player, StreamCall::Close);
    let late = MemoryRing::new(player.size);
    session.audio.ring(player.stream, late.clone(), session.now);
    assert_eq!(late.ended(), Some(StreamEnd::Gone));
}
