// SPDX-License-Identifier: GPL-3.0-only
use std::collections::VecDeque;
use std::mem;
use std::time::Duration;

use librehup_audio_convert::{Encoder, Quantize, encode_float};
use librehup_audio_mix::VehicleSamples;

use crate::convert::SamplePath;
use crate::pending::Pending;
use crate::rings::Rings;
use crate::{
    Away, ContractBreach, Converter, FormatNotPlayable, PcmFormat, Position, SampleEncoding,
    StreamFault, StreamRing, VehicleFormat,
};

#[cfg(test)]
mod tests;

pub(crate) struct Segment<C> {
    start: Position,
    format: PcmFormat,
    path: SamplePath<C>,
}

impl<E> From<FormatNotPlayable<E>> for StreamFault<E> {
    fn from(unplayable: FormatNotPlayable<E>) -> Self {
        match unplayable {
            FormatNotPlayable::Unsupported(refusal) => {
                Self::Breach(ContractBreach::UnsupportedFormat(refusal))
            }
            FormatNotPlayable::Unconvertible(error) => Self::Convert(error),
        }
    }
}

impl<C: Converter> Segment<C> {
    pub(crate) fn new(
        start: Position,
        format: PcmFormat,
        vehicle: VehicleFormat,
    ) -> Result<Self, C::Error> {
        Ok(Self {
            start,
            format,
            path: SamplePath::new(format, vehicle)?,
        })
    }

    pub(crate) const fn format(&self) -> PcmFormat {
        self.format
    }

    fn retarget(&mut self, vehicle: VehicleFormat) -> Result<(), C::Error> {
        self.path = SamplePath::new(self.format, vehicle)?;
        Ok(())
    }
}

#[derive(Debug)]
pub(crate) struct Packet {
    pub(crate) samples: VehicleSamples,
    pub(crate) from: Position,
    pub(crate) to: Position,
    pub(crate) faded_before: usize,
}

pub(crate) enum NextPacket {
    Packet(Packet),
    Waiting,
    Ended(Position),
}

type Read<T, C> = Result<T, StreamFault<<C as Converter>::Error>>;

pub(crate) struct Reader<R, C> {
    rings: Rings<R>,
    cursor: Position,
    written: Position,
    packet_from: Position,
    faded_ahead: usize,
    segment: Segment<C>,
    changes: VecDeque<Segment<C>>,
    end: Option<Position>,
    pending: Pending,
}

impl<R: StreamRing, C: Converter> Reader<R, C> {
    pub(crate) const fn new(rings: Rings<R>, segment: Segment<C>, vehicle: VehicleFormat) -> Self {
        Self {
            rings,
            cursor: Position::START,
            written: Position::START,
            packet_from: Position::START,
            faded_ahead: 0,
            segment,
            changes: VecDeque::new(),
            end: None,
            pending: Pending::new(vehicle),
        }
    }

    pub(crate) const fn rings(&mut self) -> &mut Rings<R> {
        &mut self.rings
    }

    pub(crate) const fn cursor(&self) -> Position {
        self.cursor
    }

    pub(crate) const fn format(&self) -> PcmFormat {
        self.segment.format
    }

    pub(crate) const fn vehicle(&self) -> VehicleFormat {
        self.pending.vehicle()
    }

    pub(crate) const fn holds_faded(&self) -> bool {
        self.faded_ahead > 0
    }

    pub(crate) fn queued(&self) -> u64 {
        self.written.since(self.cursor).unwrap_or(0)
    }

    pub(crate) fn next_packet(&mut self) -> Read<NextPacket, C> {
        loop {
            if let Some(samples) = self.pending.take_packet() {
                return Ok(NextPacket::Packet(self.packet(samples)));
            }
            let boundary = self.boundary();
            if boundary == Some(self.cursor) {
                self.segment.path.finish(&mut self.pending);
                if let Some(next) = self
                    .changes
                    .pop_front_if(|change| change.start == self.cursor)
                {
                    self.segment = next;
                    continue;
                }
                return Ok(match self.pending.take_padded() {
                    Some(samples) => NextPacket::Packet(self.packet(samples)),
                    None => NextPacket::Ended(self.cursor),
                });
            }
            let written = self.write_position()?;
            let count = boundary
                .and_then(|boundary| boundary.since(self.cursor))
                .map_or(self.segment.format.packet_bytes(), |left| {
                    left.min(self.segment.format.packet_bytes())
                });
            if written
                .since(self.cursor)
                .is_none_or(|queued| queued < count)
            {
                return Ok(NextPacket::Waiting);
            }
            let gain = self.rings.gain()?;
            let (rings, cursor) = (&self.rings, self.cursor);
            self.segment.path.take(
                |input| rings.copy(cursor, count, input),
                gain,
                &mut self.pending,
            )?;
            self.cursor = self.cursor.after(count);
            self.rings.publish_read(self.cursor);
            self.rings.settle(self.cursor)?;
        }
    }

    pub(crate) fn retarget(
        &mut self,
        vehicle: VehicleFormat,
        returned: VecDeque<Packet>,
    ) -> Result<(), C::Error> {
        let from = returned
            .front()
            .map_or(self.packet_from, |packet| packet.from);
        let unfinished = mem::replace(&mut self.pending, Pending::new(vehicle));
        let read = unfinished.vehicle();
        let mut held = Pending::new(read);
        let mut faded = self.faded_ahead;
        for packet in returned {
            faded += packet.samples.frames(read);
            held.push(packet.samples);
        }
        self.faded_ahead = frames_at(faded, read, vehicle);
        held.push(unfinished.into_samples());
        self.segment.retarget(vehicle)?;
        for change in &mut self.changes {
            change.retarget(vehicle)?;
        }
        self.packet_from = self.cursor;
        if !held.is_empty() {
            self.take_held(held)?;
            self.packet_from = from;
        }
        Ok(())
    }

    fn take_held(&mut self, held: Pending) -> Result<(), C::Error> {
        let read = held.vehicle();
        let (format, bytes) = match held.into_samples() {
            VehicleSamples::Untouched(bytes) => (read.pcm(), bytes),
            VehicleSamples::Float {
                samples,
                quantize: Quantize::Exact,
            } => {
                let mut bytes = Vec::new();
                Encoder::new(read.encoding()).encode(&samples, Quantize::Exact, &mut bytes);
                (read.pcm(), bytes)
            }
            VehicleSamples::Float {
                samples,
                quantize: Quantize::Dither,
            } => {
                let mut bytes = Vec::new();
                encode_float(&samples, &mut bytes);
                (read.pcm().with_encoding(SampleEncoding::Float), bytes)
            }
        };
        if format == self.segment.format {
            self.segment.path.take_untouched(&bytes, &mut self.pending);
        } else {
            let mut path = SamplePath::<C>::new(format, self.pending.vehicle())?;
            path.take_untouched(&bytes, &mut self.pending);
            path.finish(&mut self.pending);
        }
        Ok(())
    }

    pub(crate) fn at_write_position(
        &mut self,
        sent: Position,
        away: fn(Away) -> ContractBreach,
    ) -> Result<Position, ContractBreach> {
        let written = self.write_position()?;
        (sent == written)
            .then_some(written)
            .ok_or_else(|| away(Away { sent, written }))
    }

    pub(crate) fn change_format(&mut self, segment: Segment<C>) {
        let _replaced_before_it_played =
            self.changes.pop_back_if(|last| last.start == segment.start);
        self.changes.push_back(segment);
    }

    pub(crate) const fn ended(&self) -> bool {
        self.end.is_some()
    }

    pub(crate) const fn mark_end(&mut self, position: Position) {
        self.end = Some(position);
    }

    pub(crate) fn mark_end_at_written(&mut self) -> Result<(), ContractBreach> {
        self.mark_end_after_written(Duration::ZERO)
    }

    pub(crate) fn mark_end_after_written(&mut self, tail: Duration) -> Result<(), ContractBreach> {
        let written = self.write_position()?;
        let written_format = self.changes.back().unwrap_or(&self.segment).format;
        self.mark_end(written.after(written_format.bytes_in(tail)));
        Ok(())
    }

    pub(crate) const fn cancel_end(&mut self) {
        self.end = None;
    }

    pub(crate) fn flush(&mut self) -> Result<Position, ContractBreach> {
        let written = self.write_position()?;
        while let Some(next) = self.changes.pop_front_if(|change| change.start <= written) {
            self.segment = next;
        }
        self.segment
            .path
            .finish(&mut Pending::new(self.pending.vehicle()));
        self.pending = Pending::new(self.pending.vehicle());
        self.faded_ahead = 0;
        self.end = None;
        self.cursor = written;
        self.packet_from = written;
        self.rings.publish_read(written);
        self.rings.settle(written)?;
        Ok(written)
    }

    pub(crate) fn restart(
        &mut self,
        format: PcmFormat,
        vehicle: VehicleFormat,
    ) -> Read<Position, C> {
        let written = self.flush()?;
        self.segment = Segment::new(written, format, vehicle).map_err(StreamFault::Convert)?;
        self.pending = Pending::new(vehicle);
        Ok(written)
    }

    fn write_position(&mut self) -> Result<Position, ContractBreach> {
        let written = self.rings.write_position(self.cursor)?;
        if !self.at_frame(written) {
            return Err(ContractBreach::NotAtFrame(written));
        }
        self.written = written;
        Ok(written)
    }

    fn at_frame(&self, position: Position) -> bool {
        let segment = self
            .changes
            .iter()
            .rev()
            .find(|change| change.start <= position)
            .unwrap_or(&self.segment);
        position
            .since(segment.start)
            .is_some_and(|bytes| bytes % segment.format.frame_bytes() == 0)
    }

    fn boundary(&self) -> Option<Position> {
        [self.changes.front().map(|change| change.start), self.end]
            .into_iter()
            .flatten()
            .min()
    }

    fn packet(&mut self, samples: VehicleSamples) -> Packet {
        let from = mem::replace(&mut self.packet_from, self.cursor);
        let faded_before = self.faded_ahead.min(samples.frames(self.vehicle()));
        self.faded_ahead -= faded_before;
        Packet {
            samples,
            from,
            to: self.cursor,
            faded_before,
        }
    }
}

fn frames_at(frames: usize, from: VehicleFormat, to: VehicleFormat) -> usize {
    let (from, to) = (from.sample_rate(), to.sample_rate());
    if from == to {
        return frames;
    }
    let frames = u128::try_from(frames).unwrap_or(u128::MAX);
    let lasting = frames.saturating_mul(u128::from(to)) / u128::from(from);
    usize::try_from(lasting).unwrap_or(usize::MAX)
}
