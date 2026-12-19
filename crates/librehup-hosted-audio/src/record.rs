// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeSet;
use std::mem;
use std::num::{NonZeroU32, NonZeroUsize};
use std::time::Duration;

use librehup_audio_mix::Bus;
use librehup_hosted_apps::BindingId;

use crate::capture::{Capture, CaptureActivity, CaptureRefusal, CaptureSource};
use crate::pacer::{Held, Paced};
use crate::reader::Segment;
use crate::size::Sizer;
use crate::source::{Opening, Producer, SourceAudio, SourceRing, SourceStream, Sources};
use crate::stream::Stream;
use crate::vehicle::{LayerStreams, Mix, Playing, PlayingStream, Vehicle};
use crate::{
    CapturedAudioDropped, ContractBreach, Converter, Count, DeviceOutputId, Effect,
    FormatNotPlayable, Malformed, MixLayer, NotPlayableOnVehicle, Opened, PcmFormat, Position,
    Refusal, RingMemory, SentFormat, Source, StreamCall, StreamEnd, StreamFailure, StreamFault,
    StreamId, StreamRing, VehicleAudioEvent, VehicleFocus, VehicleFormat,
};

#[cfg(test)]
mod tests;

pub struct HostedAudio<R, C: Converter> {
    memory: RingMemory,
    vehicle: VehicleChannel,
    sources: Sources<R, C>,
    sounding: Sounding,
    last_stream: StreamId,
    effects: Vec<Effect>,
    failures: Vec<StreamFailure<C::Error>>,
}

enum VehicleChannel {
    Silent,
    Plays(Vehicle),
}

#[derive(Default)]
struct Sounding {
    foreground: Option<Source>,
    background: Option<Source>,
}

impl<R: StreamRing, C: Converter> HostedAudio<R, C> {
    #[must_use]
    pub const fn new(memory: RingMemory) -> Self {
        Self {
            memory,
            vehicle: VehicleChannel::Silent,
            sources: Sources::new(),
            sounding: Sounding {
                foreground: None,
                background: None,
            },
            last_stream: StreamId::new(0),
            effects: Vec::new(),
            failures: Vec::new(),
        }
    }

    pub fn vehicle(&mut self, event: VehicleAudioEvent, now: Duration) {
        match event {
            VehicleAudioEvent::FormatsAccepted { formats, credit } => {
                if matches!(
                    mem::replace(&mut self.vehicle, VehicleChannel::Silent),
                    VehicleChannel::Plays(_)
                ) {
                    for source in self.sources.values_mut() {
                        self.effects.extend(source.leave_vehicle_format());
                    }
                }
                self.sounding.clear();
                let vehicle = Vehicle::new(formats, credit);
                for source in self.sources.values_mut() {
                    self.effects
                        .extend(source.producer.offer(vehicle.richest_format()));
                }
                self.vehicle = VehicleChannel::Plays(vehicle);
            }
            VehicleAudioEvent::Focus(focus) => self.focus_changed(focus),
            VehicleAudioEvent::CreditReturned(packets) => self.credit_returned(packets, now),
            VehicleAudioEvent::Ended => self.withdraw(),
        }
        self.reconcile(now);
    }

    pub fn follow(&mut self, attached: &BTreeSet<BindingId>, now: Duration) {
        let gone: Vec<_> = self
            .sources
            .apps_mut()
            .filter(|(binding, _)| !attached.contains(binding))
            .map(|(_, app)| app.source())
            .collect();
        for source in gone {
            if let Some(mut gone) = self.sources.remove(source) {
                gone.audio.end(StreamEnd::Gone);
            }
            self.sounding.remove(source);
        }
        for binding in attached {
            if let Some(app) = self.sources.add_app(*binding, self.memory)
                && let VehicleChannel::Plays(vehicle) = &self.vehicle
            {
                self.effects
                    .extend(app.producer.offer(vehicle.richest_format()));
            }
        }
        self.reconcile(now);
    }

    /// # Errors
    /// Returns an error for a format that librehup does not play or cannot convert, and for an
    /// app without the audio channel.
    pub fn open(
        &mut self,
        binding: BindingId,
        format: SentFormat,
        layer: MixLayer,
        now: Duration,
    ) -> Result<Opened, Refusal> {
        let source = Source::App(binding);
        let Some(opening) = self.sources.get_mut(source) else {
            return Err(Refusal::Gone);
        };
        let (segment, vehicle, credit) = self
            .vehicle
            .playable(format)
            .map_err(|cause| report_refusal(source, cause, &mut self.failures))?;
        let size = opening.sizer.start(credit, segment.format());
        let stream = next_stream(&mut self.last_stream);
        opening.audio.end(StreamEnd::Replaced);
        opening.audio = SourceAudio::Opening(Opening {
            stream,
            layer,
            segment,
            vehicle,
        });
        self.reconcile(now);
        Ok(Opened { stream, size })
    }

    /// # Errors
    /// Returns an error for a format that librehup cannot convert, while the vehicle does not play
    /// any channel, and for a chunk too large for the largest ring.
    pub fn capture(
        &mut self,
        format: PcmFormat,
        chunk_bytes: NonZeroUsize,
        activity: CaptureActivity,
        now: Duration,
    ) -> Result<Capture, CaptureRefusal> {
        let (segment, vehicle, credit) = self
            .vehicle
            .playable(format.into())
            .map_err(|cause| report_refusal(Source::OtherDeviceApps, cause, &mut self.failures))?;
        let (captured, ring, writer) =
            CaptureSource::open(self.memory, credit, format, chunk_bytes, activity)?;
        let stream = next_stream(&mut self.last_stream);
        let opening = Opening {
            stream,
            layer: MixLayer::Background,
            segment,
            vehicle,
        };
        if let Some(mut replaced) =
            self.sources
                .add_capture(self.memory, captured, ring, opening, now)
        {
            replaced.audio.end(StreamEnd::Replaced);
        }
        match activity {
            CaptureActivity::Continuous => {
                self.sound(Source::OtherDeviceApps, MixLayer::Background);
            }
            CaptureActivity::Reported { .. } => self.sounding.remove(Source::OtherDeviceApps),
        }
        self.reconcile(now);
        Ok(Capture { stream, writer })
    }

    pub fn close_capture(&mut self, stream: StreamId, now: Duration) {
        if let Some(capture) = self.sources.get_mut(Source::OtherDeviceApps) {
            capture.end_stream(stream, StreamEnd::Gone);
        }
        self.reconcile(now);
    }

    pub fn capture_active(&mut self, stream: StreamId, active: bool, now: Duration) {
        let source = Source::OtherDeviceApps;
        let reported = self.sources.get_mut(source).map_or(Ok(false), |capture| {
            capture.report_capture_activity(stream, active, now)
        });
        match reported {
            Ok(true) => self.sound(source, MixLayer::Background),
            Ok(false) => {}
            Err(fault) => self.fail(source, fault),
        }
        self.reconcile(now);
    }

    /// # Errors
    /// Returns an error while the vehicle does not play any channel and for a format that librehup
    /// cannot convert.
    pub fn play_device_output(
        &mut self,
        output: DeviceOutputId,
        format: PcmFormat,
        ring: impl StreamRing + 'static,
        now: Duration,
    ) -> Result<(), NotPlayableOnVehicle<C::Error>> {
        let source = Source::DeviceOutput(output);
        let (segment, vehicle, _paced_by_the_app_not_by_credit) =
            self.vehicle.playable(format.into())?;
        let opening = Opening {
            stream: next_stream(&mut self.last_stream),
            layer: MixLayer::Background,
            segment,
            vehicle,
        };
        let ring = Box::new(ring);
        if let Some(mut replaced) =
            self.sources
                .add_device_output(self.memory, output, ring, opening, now)
        {
            replaced.audio.end(StreamEnd::Replaced);
        }
        self.sound(source.sounds_as(), MixLayer::Background);
        self.reconcile(now);
        Ok(())
    }

    pub fn end_device_output(&mut self, output: DeviceOutputId, now: Duration) {
        let source = Source::DeviceOutput(output);
        let marked = self
            .sources
            .get_mut(source)
            .and_then(SourceStream::open_stream)
            .map(Stream::mark_end_at_written);
        if let Some(Err(fault)) = marked {
            self.fail(source, fault);
        }
        self.reconcile(now);
    }

    pub fn resume_capture(&mut self, now: Duration) {
        if let VehicleChannel::Plays(vehicle) = &mut self.vehicle {
            vehicle.forget_loss();
        }
        self.reconcile(now);
    }

    pub fn ring(&mut self, stream: StreamId, memory: R, now: Duration) {
        self.sources.hand_app_ring(stream, memory, now);
    }

    pub fn call(&mut self, stream: StreamId, call: StreamCall, now: Duration) {
        let Some((source, open)) = self.find_app_stream(stream) else {
            return;
        };
        match call {
            StreamCall::Play => {
                open.play();
                let layer = open.layer();
                self.sound(source, layer);
            }
            StreamCall::Pause => open.pause(),
            StreamCall::End(position) => {
                if let Err(fault) = open.mark_end(position) {
                    self.fail(source, fault);
                }
            }
            StreamCall::Close => self.end(source, StreamEnd::Gone),
            StreamCall::CollectRings => open.collect_rings(),
        }
        self.reconcile(now);
    }

    pub fn change_format(
        &mut self,
        stream: StreamId,
        position: Result<Position, Malformed>,
        format: SentFormat,
        now: Duration,
    ) {
        if matches!(self.vehicle, VehicleChannel::Silent) {
            return;
        }
        let Some((source, open)) = self.find_app_stream(stream) else {
            return;
        };
        let changed = PcmFormat::try_from(format)
            .map_err(|refusal| StreamFault::Breach(ContractBreach::UnsupportedFormat(refusal)))
            .and_then(|format| open.change_format(position, format));
        if let Err(fault) = changed {
            self.fail(source, fault);
        }
        self.reconcile(now);
    }

    pub fn flush(&mut self, stream: StreamId, now: Duration) -> Option<Count> {
        let (source, open) = self.find_app_stream(stream)?;
        let generation = open.flush(now);
        let generation = match generation {
            Ok(generation) => Some(generation),
            Err(fault) => {
                self.fail(source, fault);
                None
            }
        };
        self.reconcile(now);
        generation
    }

    #[must_use]
    pub const fn requests_vehicle_focus(&self) -> bool {
        match &self.vehicle {
            VehicleChannel::Plays(vehicle) => vehicle.requested(),
            VehicleChannel::Silent => false,
        }
    }

    #[must_use]
    pub fn deadline(&self) -> Option<Duration> {
        match &self.vehicle {
            VehicleChannel::Plays(vehicle) => vehicle.next_slot(),
            VehicleChannel::Silent => None,
        }
    }

    pub fn advance(&mut self, now: Duration) {
        while let Some(at) = self.deadline().filter(|at| *at <= now) {
            self.run_slot(at);
        }
    }

    pub fn take_effects(&mut self) -> Vec<Effect> {
        mem::take(&mut self.effects)
    }

    pub fn take_failures(&mut self) -> Vec<StreamFailure<C::Error>> {
        mem::take(&mut self.failures)
    }

    pub fn take_dropped(&mut self) -> Vec<CapturedAudioDropped> {
        self.sources
            .values_mut()
            .flat_map(|source| source.producer.take_dropped())
            .collect()
    }

    fn run_slot(&mut self, at: Duration) {
        let VehicleChannel::Plays(vehicle) = &mut self.vehicle else {
            return;
        };
        let Some((mix, pacer, mut sender)) = vehicle.pacer(&mut self.effects) else {
            return;
        };
        let format = sender.format();
        let mut mixed = mixed_streams(&mut self.sources, mix);
        let slots = pacer.slot(paced_streams(&mut mixed, format), &mut sender);
        let mut faults = Vec::new();
        for (mixed, slot) in mixed.into_iter().zip(slots) {
            match slot {
                Ok(slot) => {
                    if let Some(size) = mixed.stream.played_slot(at, slot, format, mixed.sizer) {
                        let stream = mixed.stream.id();
                        self.effects
                            .extend(mixed.producer.ring_resized(stream, size));
                    }
                }
                Err(fault) => faults.push((mixed.source, fault)),
            }
        }
        for (source, fault) in faults {
            self.fail(source, fault);
        }
        self.reconcile(at);
    }

    fn credit_returned(&mut self, packets: u32, now: Duration) {
        let VehicleChannel::Plays(vehicle) = &mut self.vehicle else {
            return;
        };
        vehicle.returned(packets, now, &mut self.effects);
        let Some((mix, pacer, mut sender)) = vehicle.pacer(&mut self.effects) else {
            return;
        };
        let format = sender.format();
        let mut mixed = mixed_streams(&mut self.sources, mix);
        let sent = pacer.credit_returned(paced_streams(&mut mixed, format), &mut sender);
        let faults: Vec<_> = mixed
            .into_iter()
            .zip(sent)
            .filter_map(|(mixed, sent)| sent.err().map(|fault| (mixed.source, fault)))
            .collect();
        for (source, fault) in faults {
            self.fail(source, fault);
        }
    }

    fn focus_changed(&mut self, focus: VehicleFocus) {
        if let VehicleChannel::Plays(vehicle) = &mut self.vehicle {
            vehicle.focus_changed(focus);
        }
        if focus == VehicleFocus::Lost {
            for sounding in self.sounding.sources() {
                self.tell(sounding, focus);
            }
            self.sounding.clear();
        }
    }

    fn sound(&mut self, source: Source, layer: MixLayer) {
        self.sounding.remove(source);
        let replaced = self.sounding.source_in_mut(layer).replace(source);
        let mut crossing = false;
        if let Some(replaced) = replaced {
            for entry in self.sources.sounding_as_mut(replaced) {
                crossing |= entry.audio.cross_out_if_sounding();
            }
        }
        self.cross_in(source, crossing);
        if let Some(replaced) = replaced {
            self.tell(replaced, VehicleFocus::Lost);
        }
    }

    fn cross_in(&mut self, source: Source, replacing: bool) {
        for entry in self.sources.sounding_as_mut(source) {
            entry.audio.cross_in(replacing);
        }
    }

    fn tell_sounding(&mut self, foreground_plays: bool) {
        let focus = match &self.vehicle {
            VehicleChannel::Plays(vehicle) => vehicle.held_focus(),
            VehicleChannel::Silent => None,
        };
        let Some(focus) = focus else {
            return;
        };
        if let Some(foreground) = self.sounding.foreground {
            self.tell(foreground, focus);
        }
        if let Some(background) = self.sounding.background {
            let under = if foreground_plays {
                focus.lowered()
            } else {
                focus
            };
            self.tell(background, under);
        }
    }

    fn tell(&mut self, source: Source, focus: VehicleFocus) {
        let told = self
            .sources
            .get_mut(source)
            .and_then(|source| source.producer.tell(focus));
        self.effects.extend(told);
    }

    fn withdraw(&mut self) {
        if matches!(
            mem::replace(&mut self.vehicle, VehicleChannel::Silent),
            VehicleChannel::Plays(_)
        ) {
            for source in self.sources.values_mut() {
                self.effects.extend(source.withdraw());
            }
        }
        self.sounding.clear();
    }

    fn fail(&mut self, source: Source, fault: StreamFault<C::Error>) {
        if let Some(failed) = self.sources.get_mut(source) {
            failed.audio.end(fault.end());
        }
        self.failures.push(StreamFailure { source, fault });
    }

    fn end(&mut self, source: Source, end: StreamEnd) {
        if let Some(ended) = self.sources.get_mut(source) {
            ended.audio.end(end);
        }
    }

    fn sounding_in(&self, layer: MixLayer) -> impl Iterator<Item = &SourceAudio<SourceRing<R>, C>> {
        self.sounding
            .source_in(layer)
            .into_iter()
            .flat_map(|source| self.sources.sounding_as(source))
            .map(|source| &source.audio)
    }

    fn playing_in(&self, layer: MixLayer) -> Vec<PlayingStream> {
        self.sounding_in(layer)
            .filter_map(SourceAudio::playing)
            .collect()
    }

    fn streams_in(&self, layer: MixLayer) -> LayerStreams {
        LayerStreams {
            playing: self.playing_in(layer),
            fading: (self.sources.iter())
                .filter_map(|(_, entry)| entry.audio.fading_out_in(layer))
                .collect(),
        }
    }

    fn plays_in(&self, layer: MixLayer) -> bool {
        self.sounding_in(layer)
            .any(|audio| audio.playing().is_some())
    }

    fn take_back_free_layers(&mut self) {
        if !matches!(&self.vehicle, VehicleChannel::Plays(vehicle) if !vehicle.focus_taken_by_vehicle())
        {
            return;
        }
        let returning: Vec<_> = self
            .sources
            .iter()
            .filter_map(|(source, entry)| Some((source, entry.layer_taken_back()?)))
            .collect();
        for (source, layer) in returning {
            if !self.plays_in(layer) {
                *self.sounding.source_in_mut(layer) = Some(source.sounds_as());
                self.cross_in(source.sounds_as(), false);
            }
        }
    }

    fn reconcile(&mut self, now: Duration) {
        let _ended_before_this_pass = self.sources.remove_finished_device_outputs();
        self.steer_vehicle(now);
        self.follow_mix(now);
        if self.sources.remove_finished_device_outputs() {
            self.steer_vehicle(now);
        }
    }

    fn steer_vehicle(&mut self, now: Duration) {
        self.take_back_free_layers();
        let wants_focus = self
            .sounding_in(MixLayer::Foreground)
            .chain(self.sounding_in(MixLayer::Background))
            .any(SourceAudio::wants_focus);
        let [foreground, background] =
            [MixLayer::Foreground, MixLayer::Background].map(|layer| self.streams_in(layer));
        self.tell_sounding(!foreground.playing.is_empty());
        let playing = Playing::of_layers(foreground, background);
        if let VehicleChannel::Plays(vehicle) = &mut self.vehicle {
            vehicle.steer(wants_focus, playing, now, &mut self.effects);
        }
    }

    fn follow_mix(&mut self, now: Duration) {
        let VehicleChannel::Plays(vehicle) = &self.vehicle else {
            return;
        };
        let started = vehicle.started();
        let held = if vehicle.plays_sent_packets() {
            Held::Played
        } else {
            Held::Dropped
        };
        let faults: Vec<_> = self
            .sources
            .iter_mut()
            .filter_map(|(source, entry)| {
                let followed = entry.follow_mix(started, held, now);
                followed.err().map(|fault| (source, fault))
            })
            .collect();
        for (source, fault) in faults {
            self.fail(source, fault);
        }
    }

    fn find_app_stream(&mut self, id: StreamId) -> Option<(Source, &mut Stream<SourceRing<R>, C>)> {
        self.sources.apps_mut().find_map(|(_, app)| {
            let source = app.source();
            app.open_stream()
                .filter(|stream| stream.id() == id)
                .map(|stream| (source, stream))
        })
    }
}

impl VehicleChannel {
    fn playable<C: Converter>(
        &self,
        sent: SentFormat,
    ) -> Result<(Segment<C>, VehicleFormat, NonZeroU32), NotPlayableOnVehicle<C::Error>> {
        let Self::Plays(vehicle) = self else {
            return Err(NotPlayableOnVehicle::VehicleSilent);
        };
        let format = PcmFormat::try_from(sent).map_err(|refusal| {
            NotPlayableOnVehicle::Format(FormatNotPlayable::Unsupported(refusal))
        })?;
        let target = vehicle.format_for(format);
        let segment = Segment::new(Position::START, format, target).map_err(|error| {
            NotPlayableOnVehicle::Format(FormatNotPlayable::Unconvertible(error))
        })?;
        Ok((segment, target, vehicle.credit()))
    }
}

fn report_refusal<E>(
    source: Source,
    cause: NotPlayableOnVehicle<E>,
    failures: &mut Vec<StreamFailure<E>>,
) -> Refusal {
    match cause {
        NotPlayableOnVehicle::VehicleSilent => Refusal::Gone,
        NotPlayableOnVehicle::Format(FormatNotPlayable::Unsupported(refusal)) => {
            Refusal::Unsupported(refusal)
        }
        NotPlayableOnVehicle::Format(FormatNotPlayable::Unconvertible(error)) => {
            failures.push(StreamFailure {
                source,
                fault: StreamFault::Convert(error),
            });
            Refusal::Unconvertible
        }
    }
}

fn next_stream(last: &mut StreamId) -> StreamId {
    *last = last.next();
    *last
}

struct MixedStream<'a, R, C> {
    source: Source,
    stream: &'a mut Stream<R, C>,
    sizer: &'a mut Sizer,
    producer: &'a Producer,
    bus: Bus,
}

fn mixed_streams<'a, R: StreamRing, C: Converter>(
    sources: &'a mut Sources<R, C>,
    mix: &Mix,
) -> Vec<MixedStream<'a, SourceRing<R>, C>> {
    sources
        .iter_mut()
        .filter_map(|(source, entry)| {
            let SourceStream {
                audio: SourceAudio::Open(stream),
                sizer,
                producer,
            } = entry
            else {
                return None;
            };
            let bus = mix.bus(stream.id())?;
            Some(MixedStream {
                source,
                stream: &mut **stream,
                sizer,
                producer,
                bus,
            })
        })
        .collect()
}

fn paced_streams<'a, R: StreamRing, C: Converter>(
    mixed: &'a mut [MixedStream<'_, R, C>],
    vehicle: VehicleFormat,
) -> Vec<Paced<'a, R, C>> {
    mixed
        .iter_mut()
        .map(|mixed| mixed.stream.paced(vehicle, mixed.bus))
        .collect()
}

impl Sounding {
    fn source_in_mut(&mut self, layer: MixLayer) -> &mut Option<Source> {
        match layer {
            MixLayer::Foreground => &mut self.foreground,
            MixLayer::Background => &mut self.background,
        }
    }

    const fn source_in(&self, layer: MixLayer) -> Option<Source> {
        match layer {
            MixLayer::Foreground => self.foreground,
            MixLayer::Background => self.background,
        }
    }

    fn sources(&self) -> impl Iterator<Item = Source> + use<> {
        [self.foreground, self.background].into_iter().flatten()
    }

    fn remove(&mut self, source: Source) {
        for layer in [&mut self.foreground, &mut self.background] {
            *layer = layer.filter(|sounding| *sounding != source);
        }
    }

    fn clear(&mut self) {
        *self = Self::default();
    }
}
