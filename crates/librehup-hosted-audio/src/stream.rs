// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use librehup_audio_mix::{Bus, Fade};

use crate::pacer::{Held, Paced, Queue, Slot, Timing};
use crate::reader::{Reader, Segment};
use crate::rings::Rings;
use crate::size::{RingSize, Sizer};
use crate::{
    ContractBreach, Converter, Count, Malformed, MixLayer, PcmFormat, Played, Position, StreamEnd,
    StreamFault, StreamId, StreamRing, VehicleFormat,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Play {
    Paused,
    Playing,
    Drained,
}

type Run<T, C> = Result<T, StreamFault<<C as Converter>::Error>>;

pub(crate) struct Stream<R, C> {
    id: StreamId,
    layer: MixLayer,
    reader: Reader<R, C>,
    queue: Queue,
    play: Play,
    played: Played,
    fade: Fade,
}

impl<R: StreamRing, C: Converter> Stream<R, C> {
    pub(crate) fn new(
        id: StreamId,
        layer: MixLayer,
        memory: R,
        segment: Segment<C>,
        vehicle: VehicleFormat,
        now: Duration,
    ) -> Self {
        let mut stream = Self {
            id,
            layer,
            reader: Reader::new(Rings::new(memory), segment, vehicle),
            queue: Queue::default(),
            play: Play::Paused,
            played: Played {
                generation: Count::ZERO,
                position: Position::START,
                time: now,
                advancing: false,
                underruns: Count::ZERO,
            },
            fade: Fade::full(),
        };
        stream.reader.rings().publish_read(Position::START);
        stream.publish();
        stream
    }

    pub(crate) const fn id(&self) -> StreamId {
        self.id
    }

    pub(crate) const fn layer(&self) -> MixLayer {
        self.layer
    }

    pub(crate) const fn format(&self) -> PcmFormat {
        self.reader.format()
    }

    pub(crate) const fn vehicle(&self) -> VehicleFormat {
        self.reader.vehicle()
    }

    pub(crate) const fn state(&self) -> Play {
        self.play
    }

    pub(crate) fn play(&mut self) {
        self.play = Play::Playing;
        self.fade.release();
    }

    pub(crate) fn pause(&mut self) {
        self.play = Play::Paused;
        self.fade.hold();
    }

    fn sounds_in_vehicle(&self) -> bool {
        self.queue.joined() && !self.fade.is_silent()
    }

    pub(crate) fn fades_out(&self) -> bool {
        self.queue.joined()
            && self.play != Play::Drained
            && self.queue.in_flight()
            && (self.fade.fades_out() || self.fade.is_silent())
    }

    pub(crate) fn cross_out_if_sounding(&mut self) -> bool {
        let sounds = self.sounds_in_vehicle();
        if sounds {
            self.fade.cross_out();
        }
        sounds
    }

    pub(crate) fn cross_in(&mut self, replacing: bool) {
        if replacing && !self.sounds_in_vehicle() && !self.holds_faded_samples() {
            self.fade = Fade::silent();
        }
        self.fade.cross_in();
    }

    fn holds_faded_samples(&self) -> bool {
        self.queue.holds_returned() || self.reader.holds_faded()
    }

    pub(crate) fn collect_rings(&mut self) {
        self.reader.rings().collect();
    }

    pub(crate) fn arrive(&mut self, memory: R) {
        let cursor = self.reader.cursor();
        self.reader.rings().arrive(memory, cursor, &self.played);
    }

    pub(crate) fn end(mut self, end: StreamEnd) {
        self.reader.rings().end(end);
    }

    pub(crate) const fn joined(&self) -> bool {
        self.queue.joined()
    }

    pub(crate) const fn finished(&self) -> bool {
        matches!(self.play, Play::Drained) || (self.reader.ended() && !self.queue.joined())
    }

    pub(crate) const fn start(&mut self) {
        self.queue.join();
    }

    pub(crate) fn stop(&mut self, now: Duration, held: Held) {
        if self.queue.joined() {
            let resumes_at = self.queue.leave(held).unwrap_or(self.played.position);
            if held == Held::Played {
                self.fade.finish_fading_out();
            }
            self.played_at(now, resumes_at, false);
        }
    }

    pub(crate) fn paced(&mut self, vehicle: VehicleFormat, bus: Bus) -> Paced<'_, R, C> {
        Paced::new(
            &mut self.queue,
            &mut self.reader,
            &mut self.fade,
            vehicle,
            bus,
        )
    }

    pub(crate) fn played_slot(
        &mut self,
        at: Duration,
        (slot, timing): (Slot, Option<Timing>),
        vehicle: VehicleFormat,
        sizer: &mut Sizer,
    ) -> Option<RingSize> {
        match slot {
            Slot::Plays(from) => self.played_at(at, from, true),
            Slot::RunsDry(to) => {
                self.played.underruns = self.played.underruns.next();
                self.played_at(at, to, false);
            }
            Slot::FadedOut(to) => {
                self.fade.finish_fading_out();
                self.played_at(at, to, false);
            }
            Slot::Drained(end) => {
                self.play = Play::Drained;
                self.fade.finish_fading_out();
                self.played_at(at, end, false);
            }
            Slot::Waiting | Slot::Dry => {}
        }
        let size = self.reader.rings().resizable()?;
        let next = match timing {
            Some(Timing::OnTime) => {
                sizer.on_time(size, vehicle.pcm().packet_frames(), self.reader.queued())
            }
            Some(Timing::Late) => {
                sizer.late(self.reader.format().packet_bytes());
                None
            }
            None => None,
        };
        if next.is_some() {
            self.reader.rings().request();
        }
        next
    }

    pub(crate) fn change_format(
        &mut self,
        sent: Result<Position, Malformed>,
        format: PcmFormat,
    ) -> Run<(), C> {
        let start = self
            .reader
            .at_write_position(sent?, ContractBreach::FormatChangeAway)?;
        let segment =
            Segment::new(start, format, self.reader.vehicle()).map_err(StreamFault::Convert)?;
        self.reader.change_format(segment);
        Ok(())
    }

    pub(crate) fn mark_end(&mut self, sent: Result<Position, Malformed>) -> Run<(), C> {
        let end = self
            .reader
            .at_write_position(sent?, ContractBreach::EndMarkAway)?;
        self.reader.mark_end(end);
        Ok(())
    }

    pub(crate) fn mark_end_at_written(&mut self) -> Run<(), C> {
        Ok(self.reader.mark_end_at_written()?)
    }

    pub(crate) fn mark_end_after_written(&mut self, tail: Duration) -> Run<(), C> {
        Ok(self.reader.mark_end_after_written(tail)?)
    }

    pub(crate) const fn cancel_end(&mut self) {
        self.reader.cancel_end();
    }

    pub(crate) fn flush(&mut self, now: Duration) -> Run<Count, C> {
        let written = self.reader.flush()?;
        self.resume_from(written, now);
        Ok(self.played.generation)
    }

    pub(crate) fn skip_to_newest(
        &mut self,
        format: PcmFormat,
        vehicle: VehicleFormat,
        now: Duration,
    ) -> Run<(), C> {
        let written = self.reader.restart(format, vehicle)?;
        self.resume_from(written, now);
        Ok(())
    }

    fn resume_from(&mut self, written: Position, now: Duration) {
        self.queue.flush();
        if self.play == Play::Drained {
            self.play = Play::Playing;
        }
        self.played.generation = self.played.generation.next();
        self.played_at(now, written, false);
    }

    fn played_at(&mut self, time: Duration, position: Position, advancing: bool) {
        self.played = Played {
            position,
            time,
            advancing,
            ..self.played
        };
        self.publish();
    }

    fn publish(&mut self) {
        let played = self.played;
        self.reader.rings().publish_played(&played);
    }
}
