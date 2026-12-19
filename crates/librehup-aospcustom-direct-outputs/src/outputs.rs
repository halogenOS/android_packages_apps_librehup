// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::{BTreeMap, BTreeSet};
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::num::NonZeroU64;
use std::rc::Rc;
use std::time::Duration;

use librehup_hosted_audio::{
    Converter, DeviceOutputId, Gain, HostedAudio, Malformed, NotPlayableOnVehicle, OutsideRing,
    Played, Position, StreamEnd, StreamRing, duration_of, frames_in,
};

use crate::event::Registration;
use crate::format::RingFormatRefusal;
use crate::memory::OutputMemory;
use crate::ring::DirectRing;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct StreamId(i32);

impl StreamId {
    #[must_use]
    pub const fn new(id: i32) -> Self {
        Self(id)
    }
}

impl Display for StreamId {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}", self.0)
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) struct RegisteredStream {
    pub(crate) registration: Registration,
    pub(crate) stream: StreamId,
}

pub struct DeviceOutputs<M> {
    streams: BTreeMap<RegisteredStream, Output<M>>,
    last: u64,
    ended_below: i64,
    ended: BTreeSet<Registration>,
}

struct Output<M> {
    ring: Rc<DirectRing<M>>,
    reading: Reading,
}

enum Reading {
    Played(DeviceOutputId),
    Unplayed(Drain),
}

struct Drain {
    from: Duration,
    credited: u64,
}

struct LentRing<M>(Rc<DirectRing<M>>);

impl<M: OutputMemory + 'static> DeviceOutputs<M> {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            streams: BTreeMap::new(),
            last: 0,
            ended_below: 0,
            ended: BTreeSet::new(),
        }
    }

    pub(crate) fn play<R, C>(
        &mut self,
        stream: RegisteredStream,
        ring: DirectRing<M>,
        audio: &mut HostedAudio<R, C>,
        now: Duration,
    ) -> Result<(), PlayRefusal<C::Error>>
    where
        R: StreamRing,
        C: Converter,
    {
        self.end(stream, audio, now);
        let ring = Rc::new(ring);
        let (reading, played) = match ring.format() {
            Ok(format) => {
                self.last += 1;
                let output = DeviceOutputId::new(self.last);
                let lent = LentRing(Rc::clone(&ring));
                let played = audio
                    .play_device_output(output, format, lent, now)
                    .map_err(PlayRefusal::Hosted);
                (Reading::Played(output), played)
            }
            Err(refusal) => (
                Reading::Unplayed(Drain::new(now)),
                Err(PlayRefusal::Format(refusal)),
            ),
        };
        self.streams.extend([(stream, Output { ring, reading })]);
        played
    }

    pub(crate) fn end<R: StreamRing, C: Converter>(
        &mut self,
        stream: RegisteredStream,
        audio: &mut HostedAudio<R, C>,
        now: Duration,
    ) {
        if let Some(output) = self.streams.remove(&stream) {
            output.end(audio, now);
        }
    }

    pub(crate) fn end_registration<R: StreamRing, C: Converter>(
        &mut self,
        registration: Registration,
        ended_below: i64,
        audio: &mut HostedAudio<R, C>,
        now: Duration,
    ) {
        self.ended_below = self.ended_below.max(ended_below);
        if registration.number() >= self.ended_below {
            self.ended.extend([registration]);
        }
        self.ended
            .retain(|ended| ended.number() >= self.ended_below);
        let ended = self
            .streams
            .extract_if(.., |stream, _| stream.registration == registration);
        for (_, output) in ended {
            output.end(audio, now);
        }
    }

    pub(crate) fn has_ended(&self, registration: Registration) -> bool {
        registration.number() < self.ended_below || self.ended.contains(&registration)
    }

    pub fn consume_due<R: StreamRing, C: Converter>(
        &mut self,
        audio: &mut HostedAudio<R, C>,
        now: Duration,
    ) {
        let closed = self
            .streams
            .extract_if(.., |_, output| output.ring.closed());
        for (_, output) in closed {
            output.end(audio, now);
        }
        for output in self.streams.values_mut() {
            output.consume_due(now);
        }
    }

    #[must_use]
    pub fn deadline(&self) -> Option<Duration> {
        self.streams.values().filter_map(Output::deadline).min()
    }
}

impl<M: OutputMemory + 'static> Default for DeviceOutputs<M> {
    fn default() -> Self {
        Self::new()
    }
}

impl<M: OutputMemory> Output<M> {
    fn end<R: StreamRing, C: Converter>(self, audio: &mut HostedAudio<R, C>, now: Duration) {
        if let Reading::Played(output) = self.reading {
            audio.end_device_output(output, now);
        }
    }

    fn consume_due(&mut self, now: Duration) {
        match &mut self.reading {
            Reading::Played(_) if Rc::strong_count(&self.ring) == 1 => {
                self.reading = Reading::Unplayed(Drain::new(now));
            }
            Reading::Played(_) => {}
            Reading::Unplayed(drain) => drain.consume(&self.ring, now),
        }
    }

    fn deadline(&self) -> Option<Duration> {
        match &self.reading {
            Reading::Played(_) => None,
            Reading::Unplayed(drain) => Some(drain.next_half_ring(&self.ring)),
        }
    }
}

impl Drain {
    const fn new(from: Duration) -> Self {
        Self { from, credited: 0 }
    }

    fn consume<M: OutputMemory>(&mut self, ring: &DirectRing<M>, now: Duration) {
        let came_due = frames_in(now.saturating_sub(self.from), ring.sample_rate());
        let due = came_due - self.credited;
        if ring.consume_unplayed(due) < due {
            *self = Self::new(now);
        } else {
            self.credited = came_due;
        }
    }

    fn next_half_ring<M: OutputMemory>(&self, ring: &DirectRing<M>) -> Duration {
        let half_ring = ring.capacity_frames().get().div_ceil(2);
        self.from
            .saturating_add(duration_of(self.credited + half_ring, ring.sample_rate()))
    }
}

impl<M: OutputMemory> StreamRing for LentRing<M> {
    fn capacity(&self) -> NonZeroU64 {
        self.0.capacity()
    }

    fn write_position(&mut self) -> Result<Position, Malformed> {
        self.0.write_position()
    }

    fn moved_at(&self) -> Result<Option<Position>, Malformed> {
        Ok(None)
    }

    fn copy(&self, offset: u64, count: u64, into: &mut Vec<u8>) -> Result<(), OutsideRing> {
        self.0.copy(offset, count, into)
    }

    fn publish_read(&mut self, position: Position) {
        self.0.publish_read(position);
    }

    fn publish_played(&mut self, _the_writer_reads_no_played_position: &Played) {}

    fn end(&mut self, _the_writer_learns_only_the_read_position: StreamEnd) {}

    fn gain(&self) -> Result<Gain, Malformed> {
        self.0.gain()
    }
}

#[derive(Debug, PartialEq)]
pub enum PlayRefusal<E> {
    Format(RingFormatRefusal),
    Hosted(NotPlayableOnVehicle<E>),
}

impl<E> Display for PlayRefusal<E> {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Format(_) => "librehup does not play the format of the ring",
            Self::Hosted(_) => "the hosted audio does not play the ring",
        })
    }
}

impl<E: StdError + 'static> StdError for PlayRefusal<E> {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Format(refusal) => Some(refusal),
            Self::Hosted(refusal) => Some(refusal),
        }
    }
}
