// SPDX-License-Identifier: GPL-3.0-only
use std::num::{NonZeroU32, NonZeroU64};

use super::{PageSize, RingMemory, RingSize, Sizer};
use crate::test_support::stereo;
use crate::{PcmFormat, SampleEncoding};

const PAGE_BYTES: u64 = 4096;
const PAGE: PageSize = match NonZeroU64::new(PAGE_BYTES) {
    Some(bytes) => PageSize::new(bytes),
    None => panic!(),
};
const CREDIT: NonZeroU32 = match NonZeroU32::new(4) {
    Some(credit) => credit,
    None => panic!(),
};
const MEMORY: RingMemory = RingMemory::new(PAGE, u64::MAX);

fn song() -> PcmFormat {
    PcmFormat::new(48_000, SampleEncoding::Pcm16, stereo())
        .unwrap_or_else(|_| panic!("the song plays"))
}

fn frames() -> u64 {
    song().packet_frames()
}

fn packet() -> u64 {
    song().packet_bytes()
}

fn start() -> RingSize {
    PAGE.start_size(CREDIT, song())
}

const fn pages(bytes: u64) -> u64 {
    bytes.div_ceil(PAGE_BYTES) * PAGE_BYTES
}

fn grown(memory: RingMemory, run: u64, late: u64) -> (Sizer, RingSize) {
    let mut sizer = Sizer::new(memory);
    let size = sizer.start(CREDIT, song());
    for _ in 0..run {
        assert_eq!(sizer.on_time(size, frames(), packet()), None);
    }
    for _ in 0..late {
        sizer.late(packet());
    }
    let size = sizer
        .on_time(size, frames(), packet())
        .unwrap_or_else(|| panic!("the ring grows"));
    (sizer, size)
}

#[test]
fn starts_at_the_credit_of_the_vehicle_in_whole_pages() {
    assert_eq!(start().bytes(), pages(u64::from(CREDIT.get()) * packet()));
    assert_eq!(Sizer::new(MEMORY).start(CREDIT, song()), start());
}

#[test]
fn starts_no_larger_than_the_largest_ring_of_the_platform() {
    let largest = RingMemory::new(PAGE, PAGE_BYTES);
    let size = Sizer::new(largest).start(NonZeroU32::MAX, song());
    assert_eq!(size.bytes(), PAGE_BYTES);
}

#[test]
fn grows_by_what_the_vehicle_played_while_the_app_was_late() {
    let (_, size) = grown(MEMORY, 5, 3);
    assert_eq!(size.bytes(), pages(start().bytes() + 3 * packet()));
}

#[test]
fn grows_at_most_to_twice_its_size_for_one_late_stretch() {
    let (_, size) = grown(MEMORY, 5, 1000);
    assert_eq!(size.bytes(), 2 * start().bytes());
}

#[test]
fn grows_no_further_than_the_largest_ring_of_the_platform() {
    let largest = start().bytes() + PAGE_BYTES;
    let (mut sizer, size) = grown(RingMemory::new(PAGE, largest + 1), 5, 3);
    assert_eq!(size.bytes(), largest);
    sizer.late(packet());
    assert_eq!(sizer.on_time(size, frames(), packet()), None);
}

#[test]
fn the_next_stream_starts_at_the_size_in_use() {
    let (mut sizer, size) = grown(MEMORY, 5, 3);
    assert_eq!(sizer.start(CREDIT, song()), size);
    let larger = CREDIT.saturating_mul(CREDIT);
    assert_eq!(sizer.start(larger, song()), PAGE.start_size(larger, song()));
}

#[test]
fn shrinks_by_the_unused_room_once_on_time_longer_than_ever_before() {
    let (mut sizer, size) = grown(MEMORY, 5, 3);
    let least = 3 * PAGE_BYTES;
    for queued in [least + 7000, least, least + 700, least + 9000, least + 1700] {
        assert_eq!(sizer.on_time(size, frames(), queued), None);
    }
    let smaller = sizer.on_time(size, frames(), least + 3700);
    assert_eq!(smaller.map(RingSize::bytes), Some(size.bytes() - least));
}

#[test]
fn shrinks_no_further_than_the_start_size() {
    let (mut sizer, size) = grown(MEMORY, 0, 3);
    let smaller = sizer.on_time(size, frames(), size.bytes());
    assert_eq!(smaller, Some(start()));
}

#[test]
fn keeps_the_size_while_the_app_used_all_but_part_of_a_page() {
    let (mut sizer, size) = grown(MEMORY, 0, 3);
    assert_eq!(sizer.on_time(size, frames(), PAGE_BYTES - 1), None);
}

#[test]
fn counts_the_longest_run_between_two_late_stretches() {
    let (mut sizer, size) = grown(MEMORY, 2, 1);
    for _ in 0..4 {
        assert_eq!(sizer.on_time(size, frames(), 0), None);
    }
    sizer.late(packet());
    let size = sizer
        .on_time(size, frames(), 0)
        .unwrap_or_else(|| panic!("the ring grows"));
    for _ in 0..4 {
        assert_eq!(sizer.on_time(size, frames(), 2 * PAGE_BYTES), None);
    }
    let smaller = sizer.on_time(size, frames(), 2 * PAGE_BYTES);
    assert_eq!(
        smaller.map(RingSize::bytes),
        Some(size.bytes() - 2 * PAGE_BYTES)
    );
}
