// SPDX-License-Identifier: GPL-3.0-only

use std::cell::RefCell;
use std::error::Error;
use std::fmt::{Display, Formatter};
use std::num::{NonZeroU32, NonZeroU64, NonZeroUsize};
use std::rc::Rc;

use librehup_audio_convert::Quantize;

use crate::{
    ChannelLayout, ChannelPosition, Converter, Gain, Malformed, OutsideRing, PageSize, PcmFormat,
    Played, Position, RingSize, SampleEncoding, StreamEnd, StreamRing, VehicleFormat,
};

#[must_use]
pub fn stereo() -> ChannelLayout {
    ChannelLayout::new([ChannelPosition::FrontLeft, ChannelPosition::FrontRight])
}

#[must_use]
pub fn layout(count: usize) -> ChannelLayout {
    ChannelLayout::new(ChannelPosition::ALL.into_iter().take(count))
}

/// # Panics
/// Panics for a position that the shared header cannot store.
#[must_use]
pub fn at(bytes: u64) -> Position {
    Position::try_from(stored(bytes)).unwrap_or_else(|_| panic!("{bytes} is a position"))
}

/// # Panics
/// Panics when the count does not fit in 64 bits.
#[must_use]
pub fn byte_count(bytes: &[u8]) -> u64 {
    u64::try_from(bytes.len())
        .unwrap_or_else(|_| panic!("a count of {} bytes does not fit 64 bits", bytes.len()))
}

#[derive(Default)]
struct Memory {
    ring: Vec<u8>,
    write: i64,
    moved_at: Option<i64>,
    read: Option<Position>,
    played: Option<Played>,
    end: Option<StreamEnd>,
    gain: Option<Gain>,
    after_write_read: Option<Box<dyn FnOnce()>>,
}

#[derive(Clone)]
pub struct MemoryRing(Rc<RefCell<Memory>>);

impl MemoryRing {
    #[must_use]
    pub fn new(size: RingSize) -> Self {
        Self(Rc::new(RefCell::new(Memory {
            ring: vec![0; index(size.bytes())],
            ..Memory::default()
        })))
    }

    #[must_use]
    pub fn read(&self) -> Option<Position> {
        self.0.borrow().read
    }

    #[must_use]
    pub fn played(&self) -> Option<Played> {
        self.0.borrow().played
    }

    #[must_use]
    pub fn ended(&self) -> Option<StreamEnd> {
        self.0.borrow().end
    }

    pub fn store_write_position(&self, position: i64) {
        self.0.borrow_mut().write = position;
    }

    pub fn store_moved_at(&self, position: i64) {
        self.0.borrow_mut().moved_at = Some(position);
    }

    pub fn store_gain(&self, gain: Gain) {
        self.0.borrow_mut().gain = Some(gain);
    }

    pub fn after_write_position_read(&self, act: impl FnOnce() + 'static) {
        self.0.borrow_mut().after_write_read = Some(Box::new(act));
    }

    fn put(&self, position: u64, bytes: &[u8]) {
        let capacity = self.capacity().get();
        let mut memory = self.0.borrow_mut();
        for (at, byte) in (position..).zip(bytes) {
            memory.ring[index(at % capacity)] = *byte;
        }
    }
}

impl StreamRing for MemoryRing {
    fn capacity(&self) -> NonZeroU64 {
        NonZeroU64::new(byte_count(&self.0.borrow().ring))
            .unwrap_or_else(|| panic!("a ring has bytes"))
    }

    fn write_position(&mut self) -> Result<Position, Malformed> {
        let (write, after) = {
            let mut memory = self.0.borrow_mut();
            (memory.write, memory.after_write_read.take())
        };
        if let Some(act) = after {
            act();
        }
        Position::try_from(write)
    }

    fn moved_at(&self) -> Result<Option<Position>, Malformed> {
        self.0.borrow().moved_at.map(Position::try_from).transpose()
    }

    fn copy(&self, offset: u64, count: u64, into: &mut Vec<u8>) -> Result<(), OutsideRing> {
        let memory = self.0.borrow();
        let bytes = memory
            .ring
            .get(index(offset)..index(offset + count))
            .ok_or(OutsideRing)?;
        into.extend_from_slice(bytes);
        Ok(())
    }

    fn publish_read(&mut self, position: Position) {
        self.0.borrow_mut().read = Some(position);
    }

    fn publish_played(&mut self, played: &Played) {
        self.0.borrow_mut().played = Some(*played);
    }

    fn end(&mut self, end: StreamEnd) {
        self.0.borrow_mut().end = Some(end);
    }

    fn gain(&self) -> Result<Gain, Malformed> {
        Ok(self.0.borrow().gain.unwrap_or(Gain::UNITY))
    }
}

pub struct Writer {
    ring: MemoryRing,
    position: u64,
    moved_at: u64,
}

impl Writer {
    #[must_use]
    pub const fn new(ring: MemoryRing) -> Self {
        Self {
            ring,
            position: 0,
            moved_at: 0,
        }
    }

    #[must_use]
    pub const fn position(&self) -> u64 {
        self.position
    }

    #[must_use]
    pub const fn ring(&self) -> &MemoryRing {
        &self.ring
    }

    #[must_use]
    pub fn queued(&self) -> u64 {
        let read = self.ring.read().map_or(0, Position::bytes);
        self.position - read.max(self.moved_at)
    }

    /// # Panics
    /// Panics when the bytes overwrite bytes that librehup has not read.
    pub fn write(&mut self, bytes: &[u8]) {
        let count = byte_count(bytes);
        assert!(
            self.queued() + count <= self.ring.capacity().get(),
            "the app overwrites bytes not read"
        );
        self.ring.put(self.position, bytes);
        self.position += count;
        self.ring.store_write_position(stored(self.position));
    }

    pub fn write_pattern(&mut self, count: u64) {
        self.write(&pattern(self.position, count));
    }

    pub fn move_into(&mut self, ring: MemoryRing) {
        ring.store_write_position(stored(self.position));
        ring.store_moved_at(stored(self.position));
        self.ring = ring;
        self.moved_at = self.position;
    }
}

#[must_use]
pub fn pattern(from: u64, count: u64) -> Vec<u8> {
    (from..from + count)
        .map(|position| position.to_le_bytes()[0] ^ position.to_le_bytes()[1])
        .collect()
}

#[must_use]
pub fn tone(level: i16, bytes: u64) -> Vec<u8> {
    (0..bytes / 2).flat_map(|_| level.to_le_bytes()).collect()
}

/// # Panics
/// Panics when the 16-bit samples do not share one level.
#[must_use]
pub fn single_level(bytes: &[u8]) -> i16 {
    let levels: Vec<_> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|sample| i16::from_le_bytes(*sample))
        .collect();
    match levels.as_slice() {
        [first, rest @ ..] if rest.iter().all(|sample| sample == first) => *first,
        _ => panic!("the samples share one level: {levels:?}"),
    }
}

/// # Panics
/// Panics for a chunk of no bytes or of more bytes than the machine addresses.
#[must_use]
pub fn chunk(bytes: u64) -> NonZeroUsize {
    let Some(chunk) = usize::try_from(bytes).ok().and_then(NonZeroUsize::new) else {
        panic!("{bytes} bytes make no chunk");
    };
    chunk
}

const LEFT_JUSTIFIED_FULL_SCALE: f64 = 2_147_483_648.0;

pub struct Halving {
    from: PcmFormat,
    to: PcmFormat,
    held: Vec<u8>,
}

#[derive(Debug, Eq, PartialEq)]
pub struct NotHalf;

impl Display for NotHalf {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("the stream is not at twice the rate of the vehicle")
    }
}

impl Error for NotHalf {}

impl Converter for Halving {
    type Error = NotHalf;

    fn new(from: PcmFormat, to: VehicleFormat) -> Result<Self, Self::Error> {
        let to = to.pcm();
        (from.sample_rate() == 2 * to.sample_rate() && from.channels() == to.channels())
            .then(|| Self {
                from,
                to,
                held: Vec::new(),
            })
            .ok_or(NotHalf)
    }

    fn convert(
        &mut self,
        input: &[u8],
        _halving_keeps_each_sample_at_its_level: Gain,
        output: &mut Vec<f64>,
    ) {
        self.held.extend_from_slice(input);
        let pair = index(2 * self.from.frame_bytes());
        let whole = self.held.len() / pair * pair;
        let pairs: Vec<u8> = self.held.drain(..whole).collect();
        for frames in pairs.chunks_exact(pair) {
            self.keep(&frames[..pair / 2], output);
        }
    }

    fn finish(&mut self, output: &mut Vec<f64>) {
        let held = std::mem::take(&mut self.held);
        self.keep(&held, output);
    }

    fn quantize(&self) -> Quantize {
        Quantize::Exact
    }
}

impl Halving {
    fn keep(&self, frame: &[u8], output: &mut Vec<f64>) {
        let from = usize::from(self.from.encoding().bytes());
        let to = usize::from(self.to.encoding().bytes());
        for sample in frame.chunks_exact(from) {
            let mut word = [0; 4];
            word[4 - to..].copy_from_slice(&sample[from - to..]);
            output.push(f64::from(i32::from_le_bytes(word)) / LEFT_JUSTIFIED_FULL_SCALE);
        }
    }
}

fn index(value: u64) -> usize {
    usize::try_from(value).unwrap_or_else(|_| panic!("{value} is no index"))
}

fn stored(position: u64) -> i64 {
    i64::try_from(position).unwrap_or_else(|_| panic!("{position} is no stored position"))
}

/// # Panics
/// Panics for a page of no bytes.
#[must_use]
pub fn one_page(bytes: u64) -> RingSize {
    let page = NonZeroU64::new(bytes).unwrap_or_else(|| panic!("a page has bytes"));
    let mono = ChannelLayout::new([ChannelPosition::FrontLeft]);
    let smallest = PcmFormat::new(8_000, SampleEncoding::Pcm16, mono)
        .unwrap_or_else(|_| panic!("8 kHz is played"));
    PageSize::new(page).start_size(NonZeroU32::MIN, smallest)
}
