// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::cell::Cell;
use std::num::NonZeroU64;
use std::sync::atomic::{Ordering, fence};

use librehup_hosted_audio::{Gain, Malformed, OutsideRing, PcmFormat, Position};

use crate::format::RingFormatRefusal;
use crate::header::{FixedFields, FrameSource, LayoutRefusal, RingLayout, WideField, WordField};
use crate::memory::OutputMemory;

#[cfg(test)]
mod tests;

pub(crate) struct DirectRing<M> {
    memory: M,
    layout: RingLayout,
    dropped_frames: Cell<Result<u64, Malformed>>,
}

impl<M: OutputMemory> DirectRing<M> {
    pub(crate) fn open(memory: M) -> Result<Self, LayoutRefusal> {
        let layout = RingLayout::read(FixedFields::load(&memory), memory.mapped_bytes())?;
        Ok(Self {
            memory,
            layout,
            dropped_frames: Cell::new(Ok(0)),
        })
    }

    pub(crate) fn format(&self) -> Result<PcmFormat, RingFormatRefusal> {
        self.layout.pcm_format()
    }

    pub(crate) const fn sample_rate(&self) -> u32 {
        self.layout.sample_rate.get()
    }

    pub(crate) const fn capacity_frames(&self) -> NonZeroU64 {
        self.layout.capacity_frames
    }

    pub(crate) fn capacity(&self) -> NonZeroU64 {
        self.layout.capacity_bytes()
    }

    pub(crate) fn closed(&self) -> bool {
        self.memory.word(WordField::Closed) != 0
    }

    pub(crate) fn write_position(&self) -> Result<Position, Malformed> {
        let written = self.memory.wide(WideField::WritePosition);
        let stream_frames = written
            .checked_sub(self.drop_discarded_up_to(written)?)
            .ok_or(Malformed)?;
        let bytes = stream_frames
            .checked_mul(self.layout.frame_bytes.get())
            .ok_or(Malformed)?;
        Position::try_from(i64::try_from(bytes).map_err(|_| Malformed)?)
    }

    pub(crate) fn copy(
        &self,
        offset: u64,
        count: u64,
        into: &mut Vec<u8>,
    ) -> Result<(), OutsideRing> {
        let ring_at = offset
            .checked_add(count)
            .filter(|end| *end <= self.capacity().get())
            .and_then(|_| self.ring_bytes_at(offset))
            .ok_or(OutsideRing)?;
        let start = into.len();
        self.copy_wrapped(ring_at, count, into)?;
        fence(Ordering::Acquire);
        let discarded = self
            .memory
            .wide(WideField::DiscardPosition)
            .checked_mul(self.layout.frame_bytes.get())
            .ok_or(OutsideRing)?;
        let overwritten = usize::try_from(discarded.saturating_sub(ring_at).min(count))
            .map_err(|_| OutsideRing)?;
        into[start..start + overwritten].fill(0);
        Ok(())
    }

    pub(crate) fn publish_read(&self, position: Position) {
        let stream_frames = position.bytes() / self.layout.frame_bytes.get();
        let written = self.memory.wide(WideField::WritePosition);
        let read = self.dropped_frames.get().and_then(|dropped| {
            stream_frames
                .checked_add(dropped)
                .filter(|read| *read <= written)
                .ok_or(Malformed)
        });
        match read {
            Ok(read) => self.memory.publish_read_position(read),
            Err(broken) => self.dropped_frames.set(Err(broken)),
        }
    }

    pub(crate) fn gain(&self) -> Result<Gain, Malformed> {
        match self.layout.frame_source {
            FrameSource::Mixer => Ok(Gain::UNITY),
            FrameSource::App => {
                let [l0, l1, l2, l3, r0, r1, r2, r3] =
                    self.memory.wide(WideField::Gain).to_ne_bytes();
                Gain::new(
                    f32::from_ne_bytes([l0, l1, l2, l3]),
                    f32::from_ne_bytes([r0, r1, r2, r3]),
                )
                .map_err(|_out_of_range_breaks_the_contract| Malformed)
            }
        }
    }

    pub(crate) fn consume_unplayed(&self, due: u64) -> u64 {
        let consumed = self.consumed_frames();
        let written = self.memory.wide(WideField::WritePosition);
        let read = written.clamp(consumed, consumed.saturating_add(due));
        if read != consumed {
            self.memory.publish_read_position(read);
        }
        read - consumed
    }

    fn consumed_frames(&self) -> u64 {
        self.memory
            .wide(WideField::ReadPosition)
            .max(self.memory.wide(WideField::DiscardPosition))
    }

    fn drop_discarded_up_to(&self, written: u64) -> Result<u64, Malformed> {
        let read = self.memory.wide(WideField::ReadPosition);
        let discarded = self.memory.wide(WideField::DiscardPosition).min(written);
        let Some(newly_dropped) = discarded.checked_sub(read).filter(|frames| *frames > 0) else {
            return self.dropped_frames.get();
        };
        let dropped = self
            .dropped_frames
            .get()
            .and_then(|dropped| dropped.checked_add(newly_dropped).ok_or(Malformed));
        self.dropped_frames.set(dropped);
        let dropped = dropped?;
        self.memory.publish_read_position(discarded);
        Ok(dropped)
    }

    fn ring_bytes_at(&self, stream_offset: u64) -> Option<u64> {
        let frame_bytes = self.layout.frame_bytes.get();
        let capacity = self.capacity().get();
        let dropped = self.dropped_frames.get().ok()?.checked_mul(frame_bytes)?;
        let stream_read = self
            .memory
            .wide(WideField::ReadPosition)
            .checked_mul(frame_bytes)?
            .checked_sub(dropped)?;
        let ahead_of_read = (stream_offset + capacity - stream_read % capacity) % capacity;
        stream_read.checked_add(ahead_of_read)?.checked_add(dropped)
    }

    fn copy_wrapped(
        &self,
        ring_at: u64,
        count: u64,
        into: &mut Vec<u8>,
    ) -> Result<(), OutsideRing> {
        let capacity = self.capacity().get();
        let offset = ring_at % capacity;
        let first = count.min(capacity - offset);
        let frames = self.layout.frames_offset;
        self.memory.copy(frames + offset, first, into)?;
        self.memory.copy(frames, count - first, into)
    }
}
