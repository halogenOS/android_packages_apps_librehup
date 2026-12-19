// SPDX-License-Identifier: GPL-3.0-only
use std::collections::VecDeque;
use std::mem;
use std::time::Duration;

use librehup_audio_mix::{Bus, Fade};

use crate::reader::{NextPacket, Packet, Reader};
use crate::vehicle::Sender;
use crate::{Converter, Position, StreamFault, StreamRing, VehicleFormat, duration_of};

const LEAD: u64 = 1;

pub(crate) struct Pacer {
    origin: Duration,
    frames: u64,
    sent: u64,
}

#[derive(Default)]
pub(crate) struct Queue {
    unsent: VecDeque<Packet>,
    sent: VecDeque<(u64, Packet)>,
    playing: Option<Packet>,
    vehicle: Option<VehiclePlay>,
}

pub(crate) struct Paced<'a, R, C: Converter> {
    queue: &'a mut Queue,
    reader: &'a mut Reader<R, C>,
    fade: &'a mut Fade,
    vehicle: VehicleFormat,
    bus: Bus,
    supply: Supply,
    fault: Option<StreamFault<C::Error>>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum VehiclePlay {
    Waiting,
    Playing,
    Dry,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Held {
    Dropped,
    Played,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Slot {
    Waiting,
    Plays(Position),
    RunsDry(Position),
    Dry,
    FadedOut(Position),
    Drained(Position),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Timing {
    OnTime,
    Late,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Supply {
    Full,
    NoCredit,
    Waiting,
    FadedOut,
    Ended(Position),
}

type Sent<T, C> = Result<T, StreamFault<<C as Converter>::Error>>;

impl Pacer {
    pub(crate) const fn new(now: Duration) -> Self {
        Self {
            origin: now,
            frames: 0,
            sent: 0,
        }
    }

    pub(crate) fn resume(&mut self, now: Duration, rate: u32) {
        let sent_until = self
            .origin
            .saturating_add(duration_of(self.next_start(), rate));
        *self = Self::new(now.max(sent_until));
    }

    pub(crate) fn next_slot(&self, rate: u32) -> Duration {
        self.origin.saturating_add(duration_of(self.frames, rate))
    }

    pub(crate) fn slot<R: StreamRing, C: Converter>(
        &mut self,
        mut streams: Vec<Paced<'_, R, C>>,
        sender: &mut Sender,
    ) -> Vec<Sent<(Slot, Option<Timing>), C>> {
        let starts = self.frames;
        let finished: Vec<_> = streams
            .iter_mut()
            .map(|stream| stream.queue.playing.take())
            .collect();
        self.send_up_to(1, &mut streams, sender);
        let first: Vec<_> = streams.iter().map(|stream| stream.supply).collect();
        for stream in &mut streams {
            stream.queue.playing = stream
                .queue
                .sent
                .pop_front_if(|(at, _)| *at == starts)
                .map(|(_, packet)| packet);
        }
        self.frames += sender.format().pcm().packet_frames();
        self.send_up_to(LEAD, &mut streams, sender);
        streams
            .into_iter()
            .zip(finished.into_iter().zip(first))
            .map(|(stream, (finished, first))| stream.end_slot(finished, first))
            .collect()
    }

    pub(crate) fn credit_returned<R: StreamRing, C: Converter>(
        &mut self,
        mut streams: Vec<Paced<'_, R, C>>,
        sender: &mut Sender,
    ) -> Vec<Sent<(), C>> {
        if streams.iter().any(|stream| stream.queue.playing.is_some()) {
            self.send_up_to(LEAD, &mut streams, sender);
        }
        streams
            .into_iter()
            .map(|stream| stream.fault.map_or(Ok(()), Err))
            .collect()
    }

    fn send_up_to<R: StreamRing, C: Converter>(
        &mut self,
        count: u64,
        streams: &mut [Paced<'_, R, C>],
        sender: &mut Sender,
    ) {
        let packet_frames = sender.format().pcm().packet_frames();
        while self.next_start() < self.frames + count * packet_frames {
            let starts = self.next_start();
            if !sender.has_credit() {
                for stream in streams
                    .iter_mut()
                    .filter(|stream| stream.supply == Supply::Full)
                {
                    stream.supply = Supply::NoCredit;
                }
                break;
            }
            let packets: Vec<_> = streams
                .iter_mut()
                .enumerate()
                .filter_map(|(index, stream)| Some((index, stream.next()?)))
                .collect();
            if packets.is_empty() {
                break;
            }
            let timestamp = self
                .origin
                .saturating_add(duration_of(starts, sender.format().sample_rate()));
            let parts: Vec<_> = packets
                .iter()
                .map(|(index, packet)| (&packet.samples, streams[*index].bus))
                .collect();
            sender.send(timestamp, &parts);
            for (index, packet) in packets {
                streams[index].queue.sent.push_back((starts, packet));
            }
            self.sent = starts + packet_frames;
        }
    }

    fn next_start(&self) -> u64 {
        self.sent.max(self.frames)
    }
}

impl Queue {
    pub(crate) const fn joined(&self) -> bool {
        self.vehicle.is_some()
    }

    pub(crate) fn holds_returned(&self) -> bool {
        !self.unsent.is_empty()
    }

    pub(crate) fn in_flight(&self) -> bool {
        self.playing.is_some() || !self.sent.is_empty()
    }

    pub(crate) const fn join(&mut self) {
        if self.vehicle.is_none() {
            self.vehicle = Some(VehiclePlay::Waiting);
        }
    }

    pub(crate) fn leave(&mut self, held: Held) -> Option<Position> {
        self.vehicle = None;
        let mut got: VecDeque<Packet> = self.playing.take().into_iter().collect();
        got.extend(self.sent.drain(..).map(|(_, packet)| packet));
        let played_to = match held {
            Held::Dropped => {
                got.append(&mut self.unsent);
                self.unsent = got;
                None
            }
            Held::Played => got.back().map(|packet| packet.to),
        };
        self.unsent.front().map(|packet| packet.from).or(played_to)
    }

    pub(crate) fn flush(&mut self) {
        *self = Self {
            vehicle: self.vehicle.map(|_| VehiclePlay::Waiting),
            ..Self::default()
        };
    }
}

impl<'a, R: StreamRing, C: Converter> Paced<'a, R, C> {
    pub(crate) fn new(
        queue: &'a mut Queue,
        reader: &'a mut Reader<R, C>,
        fade: &'a mut Fade,
        vehicle: VehicleFormat,
        bus: Bus,
    ) -> Self {
        let supply = if fade.is_silent() {
            Supply::FadedOut
        } else {
            Supply::Full
        };
        Self {
            queue,
            reader,
            fade,
            vehicle,
            bus,
            supply,
            fault: None,
        }
    }

    fn next(&mut self) -> Option<Packet> {
        if self.supply != Supply::Full || self.fault.is_some() {
            return None;
        }
        if self.reader.vehicle() != self.vehicle {
            let returned = mem::take(&mut self.queue.unsent);
            if let Err(error) = self.reader.retarget(self.vehicle, returned) {
                self.fault = Some(StreamFault::Convert(error));
                return None;
            }
        }
        if let Some(packet) = self.queue.unsent.pop_front() {
            return Some(packet);
        }
        match self.reader.next_packet() {
            Ok(NextPacket::Packet(mut packet)) => {
                self.fade
                    .apply(self.vehicle, packet.faded_before, &mut packet.samples);
                if self.fade.is_silent() {
                    self.supply = Supply::FadedOut;
                }
                return Some(packet);
            }
            Ok(NextPacket::Waiting) if self.fade.fades_out() => self.supply = Supply::FadedOut,
            Ok(NextPacket::Waiting) => self.supply = Supply::Waiting,
            Ok(NextPacket::Ended(end)) => self.supply = Supply::Ended(end),
            Err(fault) => self.fault = Some(fault),
        }
        None
    }

    fn end_slot(self, finished: Option<Packet>, first: Supply) -> Sent<(Slot, Option<Timing>), C> {
        if let Some(fault) = self.fault {
            return Err(fault);
        }
        let waiting = self.queue.vehicle == Some(VehiclePlay::Waiting);
        let ended = [first, self.supply]
            .into_iter()
            .find_map(|supply| match supply {
                Supply::Ended(end) => Some(end),
                Supply::Full | Supply::NoCredit | Supply::Waiting | Supply::FadedOut => None,
            });
        let faded_out = self.supply == Supply::FadedOut;
        let slot = match (&self.queue.playing, ended, finished) {
            (Some(packet), _, _) => Slot::Plays(packet.from),
            (None, Some(end), _) => Slot::Drained(end),
            (None, _, Some(finished)) if faded_out => Slot::FadedOut(finished.to),
            (None, _, Some(finished)) => Slot::RunsDry(finished.to),
            (None, _, None) if waiting => Slot::Waiting,
            (None, _, None) => Slot::Dry,
        };
        let timing = match (waiting, first, self.supply) {
            (true, _, _) | (_, _, Supply::FadedOut) => None,
            (_, Supply::Waiting, _) | (_, _, Supply::Waiting) => Some(Timing::Late),
            (_, Supply::NoCredit, _) | (_, _, Supply::NoCredit) => None,
            _ => Some(Timing::OnTime),
        };
        self.queue.vehicle = Some(match slot {
            Slot::Plays(_) => VehiclePlay::Playing,
            Slot::RunsDry(_) | Slot::Dry | Slot::FadedOut(_) => VehiclePlay::Dry,
            Slot::Waiting | Slot::Drained(_) => VehiclePlay::Waiting,
        });
        Ok((slot, timing))
    }
}
