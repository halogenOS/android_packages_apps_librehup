// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::cell::RefCell;
use std::num::{NonZeroU32, NonZeroU64};
use std::rc::Rc;
use std::time::Duration;

use librehup_hosted_audio::test_support::{Halving, MemoryRing};
use librehup_hosted_audio::{
    ChannelPosition, HostedAudio, OutsideRing, PageSize, RingMemory, VehicleAudioEvent,
    VehicleChannels, VehicleEncoding, VehicleFormat, VehicleFormats,
};

use crate::format::{PCM_16_BIT, output_channel_bit};
use crate::header::{HEADER_BYTES, LAYOUT_VERSION, WideField, WordField};
use crate::memory::OutputMemory;
use crate::ring::DirectRing;

pub(crate) type Audio = HostedAudio<MemoryRing, Halving>;

const PAGE: PageSize = match NonZeroU64::new(4096) {
    Some(bytes) => PageSize::new(bytes),
    None => panic!(),
};

pub(crate) fn silent_vehicle() -> Audio {
    Audio::new(RingMemory::new(PAGE, u64::MAX))
}

pub(crate) fn playing_vehicle() -> Audio {
    let mut audio = silent_vehicle();
    let Ok(format) = VehicleFormat::new(48_000, VehicleEncoding::Pcm16, VehicleChannels::Stereo)
    else {
        panic!("the vehicle plays 48 kHz");
    };
    let Some(formats) = VehicleFormats::new([format]) else {
        panic!("the vehicle accepts a format");
    };
    audio.vehicle(
        VehicleAudioEvent::FormatsAccepted {
            formats,
            credit: NonZeroU32::MIN,
        },
        Duration::ZERO,
    );
    audio
}

pub(crate) fn full_ring_of_one_second(format: u32, rate: u32) -> HeapMemory {
    let memory = HeapMemory::new(format, rate, 4, rate);
    let frames: Vec<_> = (0..rate).map(|_| vec![0; 4]).collect();
    memory.write_frames(0, &frames);
    memory
}

pub(crate) fn opened(memory: &HeapMemory) -> DirectRing<HeapMemory> {
    DirectRing::open(memory.clone()).unwrap_or_else(|_| panic!("the ring header is valid"))
}

fn header() -> usize {
    usize::try_from(HEADER_BYTES).unwrap_or_else(|_| panic!("the header fits the memory"))
}

#[derive(Clone)]
pub(crate) struct HeapMemory(Rc<RefCell<Vec<u8>>>);

impl HeapMemory {
    pub(crate) fn new(format: u32, sample_rate: u32, frame_bytes: u32, capacity: u32) -> Self {
        let frames = usize::try_from(frame_bytes * capacity).unwrap_or(0);
        let memory = Self(Rc::new(RefCell::new(vec![0; header() + frames])));
        let stereo = output_channel_bit(ChannelPosition::FrontLeft)
            | output_channel_bit(ChannelPosition::FrontRight);
        for (field, value) in [
            (WordField::LayoutVersion, LAYOUT_VERSION),
            (
                WordField::HeaderBytes,
                u32::try_from(HEADER_BYTES).unwrap_or(0),
            ),
            (WordField::Format, format),
            (WordField::SampleRate, sample_rate),
            (WordField::ChannelMask, stereo),
            (WordField::FrameBytes, frame_bytes),
            (WordField::CapacityFrames, capacity),
        ] {
            memory.put_word(field, value);
        }
        memory
    }

    pub(crate) fn pcm16_stereo() -> Self {
        Self::new(PCM_16_BIT, 48_000, 4, 4)
    }

    pub(crate) fn put_word(&self, field: WordField, value: u32) {
        self.put(field.offset(), &value.to_ne_bytes());
    }

    fn put(&self, offset: usize, value: &[u8]) {
        self.0.borrow_mut()[offset..offset + value.len()].copy_from_slice(value);
    }

    pub(crate) fn write_frames(&self, from_frame: u64, frames: &[Vec<u8>]) {
        let frame_bytes = usize::try_from(self.word(WordField::FrameBytes)).unwrap_or(0);
        let capacity = usize::try_from(self.word(WordField::CapacityFrames)).unwrap_or(1);
        for (frame, bytes) in (from_frame..).zip(frames) {
            let slot = usize::try_from(frame).unwrap_or(0) % capacity;
            self.put(header() + slot * frame_bytes, bytes);
        }
        let written = from_frame + u64::try_from(frames.len()).unwrap_or(0);
        self.put(WideField::WritePosition.offset(), &written.to_ne_bytes());
    }

    pub(crate) fn discard_at(&self, frame: u64) {
        self.put(WideField::DiscardPosition.offset(), &frame.to_ne_bytes());
    }

    pub(crate) fn store_gain(&self, left: f32, right: f32) {
        let gain = [left.to_ne_bytes(), right.to_ne_bytes()].concat();
        self.put(WideField::Gain.offset(), &gain);
    }

    pub(crate) fn close(&self) {
        self.put_word(WordField::Closed, 1);
    }

    pub(crate) fn read_position(&self) -> u64 {
        self.wide(WideField::ReadPosition)
    }

    fn read_bytes<const N: usize>(&self, offset: usize) -> [u8; N] {
        let mut value = [0; N];
        value.copy_from_slice(&self.0.borrow()[offset..offset + N]);
        value
    }
}

impl OutputMemory for HeapMemory {
    fn mapped_bytes(&self) -> u64 {
        u64::try_from(self.0.borrow().len()).unwrap_or(0)
    }

    fn word(&self, field: WordField) -> u32 {
        u32::from_ne_bytes(self.read_bytes(field.offset()))
    }

    fn wide(&self, field: WideField) -> u64 {
        u64::from_ne_bytes(self.read_bytes(field.offset()))
    }

    fn publish_read_position(&self, frames: u64) {
        self.put(WideField::ReadPosition.offset(), &frames.to_ne_bytes());
        let wakeups = self.word(WordField::WriterFutex).wrapping_add(1);
        self.put_word(WordField::WriterFutex, wakeups);
    }

    fn copy(&self, offset: u64, count: u64, into: &mut Vec<u8>) -> Result<(), OutsideRing> {
        let bytes = self.0.borrow();
        let start = usize::try_from(offset).map_err(|_| OutsideRing)?;
        let end = usize::try_from(count)
            .ok()
            .and_then(|count| start.checked_add(count))
            .filter(|end| *end <= bytes.len())
            .ok_or(OutsideRing)?;
        into.extend_from_slice(&bytes[start..end]);
        Ok(())
    }
}
