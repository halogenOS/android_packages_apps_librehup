// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use super::Rings;
use crate::test_support::{MemoryRing, Writer, at, one_page, pattern};
use crate::{ContractBreach, Count, Malformed, Played, Position, StreamEnd};

const PLAYED: Played = Played {
    generation: Count::ZERO,
    position: Position::START,
    time: Duration::from_secs(3),
    advancing: true,
    underruns: Count::ZERO,
};

fn read(rings: &Rings<MemoryRing>, from: u64, count: u64) -> Vec<u8> {
    let mut bytes = Vec::new();
    assert_eq!(rings.copy(at(from), count, &mut bytes), Ok(()));
    bytes
}

fn written() -> (Rings<MemoryRing>, Writer) {
    let memory = MemoryRing::new(one_page(400));
    let mut writer = Writer::new(memory.clone());
    writer.write_pattern(300);
    (Rings::new(memory), writer)
}

fn arrived(cursor: u64) -> (Rings<MemoryRing>, Writer, MemoryRing) {
    let (mut rings, writer) = written();
    rings.collect();
    rings.request();
    let next = MemoryRing::new(one_page(800));
    rings.arrive(next.clone(), at(cursor), &PLAYED);
    (rings, writer, next)
}

#[test]
fn copies_across_the_end_of_the_ring() {
    let (mut rings, mut writer) = written();
    rings.publish_read(at(300));
    writer.write_pattern(200);
    assert_eq!(rings.write_position(at(300)), Ok(at(500)));
    assert_eq!(read(&rings, 300, 200), pattern(300, 200));
}

#[test]
fn refuses_a_write_position_outside_the_room_of_the_ring() {
    let (mut rings, writer) = written();
    writer.ring().store_write_position(-1);
    assert_eq!(
        rings.write_position(Position::START),
        Err(ContractBreach::Malformed(Malformed))
    );
    writer.ring().store_write_position(401);
    assert_eq!(
        rings.write_position(Position::START),
        Err(ContractBreach::WritePosition {
            from: Position::START,
            written: at(401)
        })
    );
    writer.ring().store_write_position(300);
    assert!(rings.write_position(at(301)).is_err());
}

#[test]
fn reads_the_next_ring_from_where_the_app_moved() {
    let (mut rings, mut writer) = written();
    assert_eq!(rings.resizable(), None);
    rings.collect();
    assert_eq!(rings.resizable(), Some(one_page(400)));
    rings.request();
    assert_eq!(rings.resizable(), None);
    let next = MemoryRing::new(one_page(800));
    rings.arrive(next.clone(), at(100), &PLAYED);
    assert_eq!(next.read(), Some(at(100)));
    assert_eq!(next.played(), Some(PLAYED));
    writer.move_into(next);
    writer.write_pattern(500);
    assert_eq!(rings.write_position(at(100)), Ok(at(800)));
    assert_eq!(read(&rings, 100, 700), pattern(100, 700));
    assert_eq!(rings.settle(at(299)), Ok(()));
    assert_eq!(rings.resizable(), None);
    assert_eq!(rings.settle(at(300)), Ok(()));
    assert_eq!(rings.resizable(), Some(one_page(800)));
    assert_eq!(read(&rings, 300, 500), pattern(300, 500));
}

#[test]
fn a_full_ring_moves_into_a_smaller_one_and_drains_while_the_app_writes_on() {
    let memory = MemoryRing::new(one_page(800));
    let mut writer = Writer::new(memory.clone());
    let mut rings = Rings::new(memory);
    writer.write_pattern(800);
    rings.collect();
    rings.request();
    let smaller = MemoryRing::new(one_page(400));
    rings.arrive(smaller.clone(), Position::START, &PLAYED);
    writer.move_into(smaller);
    writer.write_pattern(400);
    assert_eq!(rings.write_position(Position::START), Ok(at(1200)));
    assert_eq!(read(&rings, 0, 1200), pattern(0, 1200));
}

#[test]
fn a_move_between_two_reads_counts_where_the_app_stopped() {
    let (mut rings, mut writer, next) = arrived(0);
    writer.ring().clone().after_write_position_read(move || {
        writer.write_pattern(100);
        writer.move_into(next);
    });
    assert_eq!(rings.write_position(Position::START), Ok(at(300)));
    assert_eq!(rings.write_position(Position::START), Ok(at(400)));
}

#[test]
fn refuses_a_move_elsewhere_than_where_the_app_stopped() {
    let (mut rings, _writer, next) = arrived(0);
    next.store_write_position(400);
    next.store_moved_at(200);
    assert_eq!(
        rings.write_position(Position::START),
        Err(ContractBreach::MovedElsewhere {
            stopped: at(300),
            moved_at: at(200)
        })
    );
    next.store_moved_at(300);
    assert_eq!(rings.write_position(Position::START), Ok(at(400)));
    next.store_write_position(1101);
    assert!(rings.write_position(Position::START).is_err());
}

#[test]
fn ends_a_ring_that_was_not_requested_as_gone() {
    let (mut rings, _writer) = written();
    rings.collect();
    let unrequested = MemoryRing::new(one_page(800));
    rings.arrive(unrequested.clone(), Position::START, &PLAYED);
    assert_eq!(unrequested.ended(), Some(StreamEnd::Gone));
    assert_eq!(rings.resizable(), Some(one_page(400)));
}

#[test]
fn ends_both_rings_while_the_app_moves() {
    let (mut rings, writer, next) = arrived(0);
    rings.end(StreamEnd::Invalid);
    assert_eq!(writer.ring().ended(), Some(StreamEnd::Invalid));
    assert_eq!(next.ended(), Some(StreamEnd::Invalid));
}
