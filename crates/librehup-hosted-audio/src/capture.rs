// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::VecDeque;
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::mem;
use std::num::{NonZeroU32, NonZeroU64, NonZeroUsize};
use std::sync::mpsc::{Receiver, Sender, SyncSender, TrySendError, channel, sync_channel};
use std::time::Duration;

use crate::stream::{Play, Stream};
use crate::{
    Converter, Count, Malformed, OutsideRing, PcmFormat, Played, Position, Refusal, RingMemory,
    StreamEnd, StreamFault, StreamId, StreamRing, VehicleFormat,
};

pub struct Capture {
    pub stream: StreamId,
    pub writer: CaptureWriter,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CaptureActivity {
    Continuous,
    Reported { tail: Duration },
}

const ACTIVATION_LEAD: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CaptureRefusal {
    Stream(Refusal),
    ChunkBeyondLargestRing,
}

impl From<Refusal> for CaptureRefusal {
    fn from(refusal: Refusal) -> Self {
        Self::Stream(refusal)
    }
}

impl Display for CaptureRefusal {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Stream(_) => "librehup refused the captured stream",
            Self::ChunkBeyondLargestRing => {
                "the captured chunks need a ring larger than the largest ring"
            }
        })
    }
}

impl StdError for CaptureRefusal {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Stream(refusal) => Some(refusal),
            Self::ChunkBeyondLargestRing => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CaptureEnded;

impl Display for CaptureEnded {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("librehup ended the stream that the capture plays into")
    }
}

impl StdError for CaptureEnded {}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CapturedAudioDropped {
    pub chunks: NonZeroU64,
}

impl Display for CapturedAudioDropped {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "librehup dropped {} chunks captured from the other apps that did not fit into the ring",
            self.chunks
        )
    }
}

impl StdError for CapturedAudioDropped {}

pub struct CaptureWriter {
    chunks: SyncSender<CapturedChunk>,
    next_number: u64,
}

struct CapturedChunk {
    number: u64,
    bytes: Vec<u8>,
}

impl CaptureWriter {
    /// # Errors
    /// Returns an error once librehup ended the stream.
    pub fn write(&mut self, bytes: Vec<u8>) -> Result<(), CaptureEnded> {
        let number = self.next_number;
        self.next_number += 1;
        match self.chunks.try_send(CapturedChunk { number, bytes }) {
            Ok(()) | Err(TrySendError::Full(_)) => Ok(()),
            Err(TrySendError::Disconnected(_)) => Err(CaptureEnded),
        }
    }
}

pub(crate) struct CaptureSource {
    format: PcmFormat,
    activity: CaptureActivity,
    positioned: bool,
    dropped: Receiver<CapturedAudioDropped>,
}

impl CaptureSource {
    pub(crate) fn open(
        memory: RingMemory,
        credit: NonZeroU32,
        format: PcmFormat,
        chunk_bytes: NonZeroUsize,
        activity: CaptureActivity,
    ) -> Result<(Self, CapturedRing, CaptureWriter), CaptureRefusal> {
        let beyond_largest_ring = |_| CaptureRefusal::ChunkBeyondLargestRing;
        let chunk = u64::try_from(chunk_bytes.get()).map_err(beyond_largest_ring)?;
        let lead = match activity {
            CaptureActivity::Continuous => 0,
            CaptureActivity::Reported { .. } => format.bytes_in(ACTIVATION_LEAD),
        };
        let capacity = chunk
            .checked_add(chunk.max(format.packet_bytes()).max(lead))
            .map(|least| least.max(memory.start_size(credit, format).bytes()))
            .and_then(|bytes| memory.ring_holding(bytes))
            .and_then(|size| NonZeroU64::new(size.bytes()))
            .ok_or(CaptureRefusal::ChunkBeyondLargestRing)?;
        let waiting_chunks =
            usize::try_from(capacity.get().div_ceil(chunk)).map_err(beyond_largest_ring)?;
        let (chunks, received) = sync_channel(waiting_chunks);
        let (dropped, reported) = channel();
        let ring = CapturedRing {
            chunks: received,
            capacity,
            unread: VecDeque::new(),
            read: Position::START,
            written: Position::START,
            next_number: Some(0),
            lost: 0,
            unreported: 0,
            generation: Count::ZERO,
            dropped,
        };
        let source = Self {
            format,
            activity,
            positioned: false,
            dropped: reported,
        };
        let writer = CaptureWriter {
            chunks,
            next_number: 0,
        };
        Ok((source, ring, writer))
    }

    pub(crate) const fn play_at_start(&self) -> Play {
        match self.activity {
            CaptureActivity::Continuous => Play::Playing,
            CaptureActivity::Reported { .. } => Play::Paused,
        }
    }

    pub(crate) fn join<R: StreamRing, C: Converter>(
        &mut self,
        stream: &mut Stream<R, C>,
        vehicle: VehicleFormat,
        now: Duration,
    ) -> Result<(), StreamFault<C::Error>> {
        if mem::take(&mut self.positioned) && stream.vehicle() == vehicle {
            return Ok(());
        }
        stream.skip_to_newest(self.format, vehicle, now)
    }

    pub(crate) fn activate<R: StreamRing, C: Converter>(
        &mut self,
        stream: &mut Stream<R, C>,
        now: Duration,
    ) -> Result<bool, StreamFault<C::Error>> {
        let CaptureActivity::Reported { .. } = self.activity else {
            return Ok(false);
        };
        match stream.state() {
            Play::Playing => stream.cancel_end(),
            Play::Paused | Play::Drained => {
                stream.skip_to_newest(self.format, stream.vehicle(), now)?;
                stream.play();
                self.positioned = true;
            }
        }
        Ok(true)
    }

    pub(crate) fn deactivate<R: StreamRing, C: Converter>(
        &self,
        stream: &mut Stream<R, C>,
    ) -> Result<(), StreamFault<C::Error>> {
        match self.activity {
            CaptureActivity::Reported { tail } if stream.state() == Play::Playing => {
                stream.mark_end_after_written(tail)
            }
            CaptureActivity::Continuous | CaptureActivity::Reported { .. } => Ok(()),
        }
    }

    pub(crate) fn take_dropped(&self) -> Vec<CapturedAudioDropped> {
        self.dropped.try_iter().collect()
    }
}

pub(crate) struct CapturedRing {
    chunks: Receiver<CapturedChunk>,
    capacity: NonZeroU64,
    unread: VecDeque<u8>,
    read: Position,
    written: Position,
    next_number: Option<u64>,
    lost: u64,
    unreported: u64,
    generation: Count,
    dropped: Sender<CapturedAudioDropped>,
}

impl CapturedRing {
    fn receive(&mut self, chunk: CapturedChunk) {
        self.lost += self
            .next_number
            .map_or(0, |expected| chunk.number - expected);
        self.next_number = Some(chunk.number + 1);
        let written = self.written.after(chunk.bytes.len());
        if written
            .since(self.read)
            .is_some_and(|unread| unread <= self.capacity.get())
        {
            self.unread.extend(chunk.bytes);
            self.written = written;
            self.unreported += mem::take(&mut self.lost);
        } else {
            self.lost += 1;
        }
    }

    fn report_dropped(&mut self) {
        if let Some(chunks) = NonZeroU64::new(mem::take(&mut self.unreported)) {
            let _capture_source_outlives_its_ring =
                self.dropped.send(CapturedAudioDropped { chunks });
        }
    }

    const fn forget_dropped_before(&mut self, generation: Count) {
        self.generation = generation;
        self.next_number = None;
        self.lost = 0;
        self.unreported = 0;
    }
}

impl StreamRing for CapturedRing {
    fn capacity(&self) -> NonZeroU64 {
        self.capacity
    }

    fn write_position(&mut self) -> Result<Position, Malformed> {
        while let Ok(chunk) = self.chunks.try_recv() {
            self.receive(chunk);
        }
        Ok(self.written)
    }

    fn moved_at(&self) -> Result<Option<Position>, Malformed> {
        Ok(None)
    }

    fn copy(&self, offset: u64, count: u64, into: &mut Vec<u8>) -> Result<(), OutsideRing> {
        if count == 0 {
            return Ok(());
        }
        let read = self.read.bytes() % self.capacity.get();
        let after_read = if offset >= read {
            offset - read
        } else {
            self.capacity.get() - (read - offset)
        };
        let start = usize::try_from(after_read).map_err(|_| OutsideRing)?;
        let end = usize::try_from(count)
            .ok()
            .and_then(|count| start.checked_add(count))
            .filter(|end| *end <= self.unread.len())
            .ok_or(OutsideRing)?;
        into.extend(self.unread.range(start..end));
        Ok(())
    }

    fn publish_read(&mut self, position: Position) {
        let consumed = position
            .since(self.read)
            .and_then(|bytes| usize::try_from(bytes).ok())
            .filter(|bytes| *bytes <= self.unread.len());
        if let Some(consumed) = consumed {
            drop(self.unread.drain(..consumed));
            self.read = position;
        }
    }

    fn publish_played(&mut self, played: &Played) {
        if played.generation == self.generation {
            self.report_dropped();
        } else {
            self.forget_dropped_before(played.generation);
        }
    }

    fn end(&mut self, _: StreamEnd) {}
}
