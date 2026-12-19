// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_hosted_audio::{Gain, Malformed, Position};

use super::DirectRing;
use crate::format::{PCM_16_BIT, PCM_32_BIT, PCM_FLOAT};
use crate::header::{FRAMES_FROM_MIXER, WordField};
use crate::test_memory::HeapMemory;

fn opened(memory: &HeapMemory) -> DirectRing<HeapMemory> {
    DirectRing::open(memory.clone()).unwrap_or_else(|_| panic!("the ring header is valid"))
}

fn read(ring: &DirectRing<HeapMemory>, from: Position, bytes: u64) -> Vec<u8> {
    let capacity = ring.capacity().get();
    let offset = from.bytes() % capacity;
    let first = bytes.min(capacity - offset);
    let mut into = Vec::new();
    assert_eq!(ring.copy(offset, first, &mut into), Ok(()));
    assert_eq!(ring.copy(0, bytes - first, &mut into), Ok(()));
    ring.publish_read(from.after(bytes));
    into
}

fn frames(values: &[u8]) -> Vec<Vec<u8>> {
    values.iter().map(|value| vec![*value; 4]).collect()
}

#[test]
fn reads_the_frames_as_the_app_wrote_them_across_the_end_of_the_ring() {
    let memory = HeapMemory::pcm16_stereo();
    let ring = opened(&memory);
    memory.write_frames(0, &frames(&[1, 2, 3]));
    assert_eq!(
        read(&ring, Position::START, 12),
        frames(&[1, 2, 3]).concat()
    );
    memory.write_frames(3, &frames(&[4, 5]));
    assert_eq!(ring.write_position(), Ok(Position::START.after(20)));
    assert_eq!(
        read(&ring, Position::START.after(12), 8),
        frames(&[4, 5]).concat()
    );
    assert_eq!(memory.read_position(), 5);
}

#[test]
fn passes_float_and_int32_frames_on_byte_for_byte() {
    for format in [PCM_FLOAT, PCM_32_BIT] {
        let memory = HeapMemory::new(format, 96_000, 8, 4);
        let ring = opened(&memory);
        let frame: Vec<u8> = [0.25_f32, -1.5]
            .into_iter()
            .flat_map(f32::to_ne_bytes)
            .collect();
        memory.write_frames(0, std::slice::from_ref(&frame));
        assert_eq!(read(&ring, Position::START, 8), frame);
    }
}

#[test]
fn leaves_out_frames_that_the_writer_dropped_before_they_were_read() {
    let memory = HeapMemory::pcm16_stereo();
    let ring = opened(&memory);
    memory.write_frames(0, &frames(&[1, 2, 3]));
    assert_eq!(read(&ring, Position::START, 4), [1; 4]);
    memory.discard_at(3);
    memory.write_frames(3, &frames(&[4]));
    assert_eq!(ring.write_position(), Ok(Position::START.after(8)));
    assert_eq!(read(&ring, Position::START.after(4), 4), [4; 4]);
    assert_eq!(memory.read_position(), 4);
}

#[test]
fn silences_copied_frames_that_the_writer_dropped_during_the_copy() {
    let memory = HeapMemory::pcm16_stereo();
    let ring = opened(&memory);
    memory.write_frames(0, &frames(&[1, 2]));
    assert_eq!(ring.write_position(), Ok(Position::START.after(8)));
    memory.discard_at(1);
    assert_eq!(read(&ring, Position::START, 8), frames(&[0, 2]).concat());
}

#[test]
fn reads_the_gain_that_the_writer_stores() {
    let memory = HeapMemory::pcm16_stereo();
    memory.store_gain(0.5, 0.25);
    assert_eq!(opened(&memory).gain().ok(), Gain::new(0.5, 0.25).ok());
}

#[test]
fn plays_frames_from_the_mixer_at_unity_gain() {
    let memory = HeapMemory::pcm16_stereo();
    memory.put_word(WordField::Flags, FRAMES_FROM_MIXER);
    memory.store_gain(0.5, 0.25);
    assert_eq!(opened(&memory).gain(), Ok(Gain::UNITY));
}

#[test]
fn consumes_unplayed_frames_from_the_consumed_position_as_far_as_they_are_written() {
    let memory = HeapMemory::new(PCM_16_BIT, 48_000, 4, 8);
    let ring = opened(&memory);
    memory.write_frames(0, &frames(&[1, 2, 3, 4, 5, 6]));
    assert_eq!(ring.consume_unplayed(4), 4);
    assert_eq!(memory.read_position(), 4);
    assert_eq!(ring.consume_unplayed(4), 2);
    assert_eq!(memory.read_position(), 6);
    memory.discard_at(6);
    memory.write_frames(6, &frames(&[7]));
    assert_eq!(ring.consume_unplayed(0), 0);
    assert_eq!(memory.read_position(), 6);
}

#[test]
fn counts_frames_dropped_past_the_written_ones_once_they_are_written() {
    let memory = HeapMemory::pcm16_stereo();
    let ring = opened(&memory);
    memory.write_frames(0, &frames(&[1, 2]));
    memory.discard_at(3);
    assert_eq!(ring.write_position(), Ok(Position::START));
    memory.write_frames(2, &frames(&[3, 4]));
    assert_eq!(ring.write_position(), Ok(Position::START.after(4)));
    assert_eq!(read(&ring, Position::START, 4), [4; 4]);
    assert_eq!(memory.read_position(), 4);
}

#[test]
fn keeps_a_read_past_the_written_frames_as_malformed_and_consumes_by_the_header_alone() {
    let memory = HeapMemory::new(PCM_16_BIT, 48_000, 4, 8);
    let ring = opened(&memory);
    memory.write_frames(0, &frames(&[1, 2]));
    ring.publish_read(Position::START.after(12));
    assert_eq!(memory.read_position(), 0);
    memory.write_frames(2, &frames(&[3, 4]));
    assert_eq!(ring.write_position(), Err(Malformed));
    assert_eq!(ring.consume_unplayed(8), 4);
    assert_eq!(memory.read_position(), 4);
}

#[test]
fn reads_whether_the_writer_closed_the_ring() {
    let memory = HeapMemory::pcm16_stereo();
    let ring = opened(&memory);
    assert!(!ring.closed());
    memory.close();
    assert!(ring.closed());
}
