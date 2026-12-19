// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::mem;
use std::num::NonZeroU64;
use std::time::Duration;

use librehup_hosted_apps::BindingId;

use crate::capture::{CaptureSource, CapturedRing};
use crate::pacer::Held;
use crate::reader::Segment;
use crate::size::Sizer;
use crate::stream::{Play, Stream};
use crate::vehicle::{Mix, PlayingStream};
use crate::{
    AudioCall, CapturedAudioDropped, Converter, DeviceOutputId, Effect, Gain, Malformed, MixLayer,
    OutsideRing, Played, Position, RingMemory, RingSize, Source, StreamEnd, StreamFault, StreamId,
    StreamRing, VehicleFocus, VehicleFormat,
};

type SourceEntry<R, C> = SourceStream<SourceRing<R>, C>;

pub(crate) struct Sources<R, C>(BTreeMap<Source, SourceEntry<R, C>>);

pub(crate) struct SourceStream<R, C> {
    pub(crate) audio: SourceAudio<R, C>,
    pub(crate) sizer: Sizer,
    pub(crate) producer: Producer,
}

pub(crate) enum Producer {
    HostedApp(HostedApp),
    Device(DeviceProducer),
}

pub(crate) enum DeviceProducer {
    Capture(CaptureSource),
    Output(DeviceOutputId),
}

pub(crate) struct HostedApp {
    binding: BindingId,
    told: VehicleFocus,
}

pub(crate) enum SourceAudio<R, C> {
    Idle,
    Opening(Opening<C>),
    Open(Box<Stream<R, C>>),
}

pub(crate) struct Opening<C> {
    pub(crate) stream: StreamId,
    pub(crate) layer: MixLayer,
    pub(crate) segment: Segment<C>,
    pub(crate) vehicle: VehicleFormat,
}

pub(crate) struct SourceRing<R>(ProducerRing<R>);

enum ProducerRing<R> {
    HostedApp(R),
    Capture(CapturedRing),
    DeviceOutput(Box<dyn StreamRing>),
}

impl<R: StreamRing, C: Converter> Sources<R, C> {
    pub(crate) const fn new() -> Self {
        Self(BTreeMap::new())
    }

    pub(crate) fn add_app(
        &mut self,
        binding: BindingId,
        memory: RingMemory,
    ) -> Option<&mut SourceEntry<R, C>> {
        let producer = Producer::HostedApp(HostedApp::new(binding));
        match self.0.entry(producer.source()) {
            Entry::Vacant(vacant) => Some(vacant.insert(SourceStream::new(memory, producer))),
            Entry::Occupied(_) => None,
        }
    }

    pub(crate) fn add_capture(
        &mut self,
        memory: RingMemory,
        captured: CaptureSource,
        ring: CapturedRing,
        opening: Opening<C>,
        now: Duration,
    ) -> Option<SourceEntry<R, C>> {
        let start = captured.play_at_start();
        let capture = Producer::Device(DeviceProducer::Capture(captured));
        self.add_open(
            memory,
            capture,
            ProducerRing::Capture(ring),
            opening,
            start,
            now,
        )
    }

    pub(crate) fn add_device_output(
        &mut self,
        memory: RingMemory,
        output: DeviceOutputId,
        ring: Box<dyn StreamRing>,
        opening: Opening<C>,
        now: Duration,
    ) -> Option<SourceEntry<R, C>> {
        let device = Producer::Device(DeviceProducer::Output(output));
        let ring = ProducerRing::DeviceOutput(ring);
        self.add_open(memory, device, ring, opening, Play::Playing, now)
    }

    fn add_open(
        &mut self,
        memory: RingMemory,
        producer: Producer,
        ring: ProducerRing<R>,
        opening: Opening<C>,
        start: Play,
        now: Duration,
    ) -> Option<SourceEntry<R, C>> {
        let mut open = Stream::new(
            opening.stream,
            opening.layer,
            SourceRing(ring),
            opening.segment,
            opening.vehicle,
            now,
        );
        if start == Play::Playing {
            open.play();
        }
        let mut entry = SourceStream::new(memory, producer);
        entry.audio = SourceAudio::Open(Box::new(open));
        self.0.insert(entry.source(), entry)
    }

    pub(crate) fn remove_finished_device_outputs(&mut self) -> bool {
        let mut finished: Vec<_> = self
            .0
            .extract_if(.., |_, entry| entry.is_finished_device_output())
            .collect();
        for (_, output) in &mut finished {
            output.audio.end(StreamEnd::Gone);
        }
        !finished.is_empty()
    }

    pub(crate) fn hand_app_ring(&mut self, stream: StreamId, memory: R, now: Duration) {
        let mut unclaimed = Some(SourceRing(ProducerRing::HostedApp(memory)));
        for (_, app) in self.apps_mut() {
            unclaimed = unclaimed.and_then(|memory| app.audio.take_ring(stream, memory, now));
        }
        if let Some(mut memory) = unclaimed {
            memory.end(StreamEnd::Gone);
        }
    }

    pub(crate) fn remove(&mut self, source: Source) -> Option<SourceEntry<R, C>> {
        self.0.remove(&source)
    }

    pub(crate) fn get_mut(&mut self, source: Source) -> Option<&mut SourceEntry<R, C>> {
        self.0.get_mut(&source)
    }

    pub(crate) fn sounding_as(&self, source: Source) -> impl Iterator<Item = &SourceEntry<R, C>> {
        self.0
            .iter()
            .filter(move |(entry, _)| entry.sounds_as() == source)
            .map(|(_, entry)| entry)
    }

    pub(crate) fn sounding_as_mut(
        &mut self,
        source: Source,
    ) -> impl Iterator<Item = &mut SourceEntry<R, C>> {
        self.0
            .iter_mut()
            .filter(move |(entry, _)| entry.sounds_as() == source)
            .map(|(_, entry)| entry)
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (Source, &SourceEntry<R, C>)> {
        self.0.iter().map(|(source, entry)| (*source, entry))
    }

    pub(crate) fn iter_mut(&mut self) -> impl Iterator<Item = (Source, &mut SourceEntry<R, C>)> {
        self.0.iter_mut().map(|(source, entry)| (*source, entry))
    }

    pub(crate) fn values_mut(&mut self) -> impl Iterator<Item = &mut SourceEntry<R, C>> {
        self.0.values_mut()
    }

    pub(crate) fn apps_mut(&mut self) -> impl Iterator<Item = (BindingId, &mut SourceEntry<R, C>)> {
        self.0.values_mut().filter_map(|entry| {
            let binding = entry.producer.binding()?;
            Some((binding, entry))
        })
    }
}

impl HostedApp {
    const fn new(binding: BindingId) -> Self {
        Self {
            binding,
            told: VehicleFocus::Gain,
        }
    }

    const fn offer(&mut self, format: VehicleFormat) -> Effect {
        self.told = VehicleFocus::Gain;
        Effect::App(self.binding, AudioCall::Offer(format))
    }

    fn tell(&mut self, focus: VehicleFocus) -> Option<Effect> {
        (self.told != focus).then(|| {
            self.told = focus;
            Effect::App(self.binding, AudioCall::Focus(focus))
        })
    }

    const fn ring_resized(&self, stream: StreamId, size: RingSize) -> Effect {
        Effect::App(self.binding, AudioCall::Ring { stream, size })
    }

    const fn withdraw(&self) -> Effect {
        Effect::App(self.binding, AudioCall::Withdraw)
    }
}

impl Producer {
    pub(crate) const fn source(&self) -> Source {
        match self {
            Self::HostedApp(app) => Source::App(app.binding),
            Self::Device(device) => device.source(),
        }
    }

    const fn app(&self) -> Option<&HostedApp> {
        match self {
            Self::HostedApp(app) => Some(app),
            Self::Device(_) => None,
        }
    }

    const fn app_mut(&mut self) -> Option<&mut HostedApp> {
        match self {
            Self::HostedApp(app) => Some(app),
            Self::Device(_) => None,
        }
    }

    const fn device(&self) -> Option<&DeviceProducer> {
        match self {
            Self::HostedApp(_) => None,
            Self::Device(device) => Some(device),
        }
    }

    fn binding(&self) -> Option<BindingId> {
        self.app().map(|app| app.binding)
    }

    pub(crate) fn offer(&mut self, format: VehicleFormat) -> Option<Effect> {
        self.app_mut().map(|app| app.offer(format))
    }

    pub(crate) fn tell(&mut self, focus: VehicleFocus) -> Option<Effect> {
        self.app_mut().and_then(|app| app.tell(focus))
    }

    fn withdraw(&self) -> Option<Effect> {
        self.app().map(HostedApp::withdraw)
    }

    pub(crate) fn ring_resized(&self, stream: StreamId, size: RingSize) -> Option<Effect> {
        self.app().map(|app| app.ring_resized(stream, size))
    }

    const fn takes_free_layer_back(&self) -> bool {
        matches!(self, Self::Device(_))
    }

    fn plays_on_in_a_new_vehicle_format(&self) -> bool {
        self.device()
            .is_some_and(DeviceProducer::plays_on_in_a_new_vehicle_format)
    }

    fn ends_with_its_stream(&self) -> bool {
        self.device()
            .is_some_and(DeviceProducer::ends_with_its_stream)
    }

    fn join<R: StreamRing, C: Converter>(
        &mut self,
        stream: &mut Stream<R, C>,
        vehicle: VehicleFormat,
        now: Duration,
    ) -> Result<(), StreamFault<C::Error>> {
        match self {
            Self::HostedApp(_) => Ok(()),
            Self::Device(device) => device.join(stream, vehicle, now),
        }
    }

    pub(crate) fn take_dropped(&self) -> Vec<CapturedAudioDropped> {
        self.device()
            .map_or_else(Vec::new, DeviceProducer::take_dropped)
    }
}

impl DeviceProducer {
    const fn source(&self) -> Source {
        match self {
            Self::Capture(_) => Source::OtherDeviceApps,
            Self::Output(output) => Source::DeviceOutput(*output),
        }
    }

    const fn plays_on_in_a_new_vehicle_format(&self) -> bool {
        matches!(self, Self::Capture(_))
    }

    const fn ends_with_its_stream(&self) -> bool {
        matches!(self, Self::Output(_))
    }

    fn join<R: StreamRing, C: Converter>(
        &mut self,
        stream: &mut Stream<R, C>,
        vehicle: VehicleFormat,
        now: Duration,
    ) -> Result<(), StreamFault<C::Error>> {
        match self {
            Self::Capture(capture) => capture.join(stream, vehicle, now),
            Self::Output(_) => Ok(()),
        }
    }

    fn take_dropped(&self) -> Vec<CapturedAudioDropped> {
        match self {
            Self::Capture(capture) => capture.take_dropped(),
            Self::Output(_) => Vec::new(),
        }
    }
}

impl<R: StreamRing, C: Converter> SourceStream<R, C> {
    const fn new(memory: RingMemory, producer: Producer) -> Self {
        Self {
            audio: SourceAudio::Idle,
            sizer: Sizer::new(memory),
            producer,
        }
    }

    pub(crate) const fn source(&self) -> Source {
        self.producer.source()
    }

    fn is_finished_device_output(&self) -> bool {
        self.producer.ends_with_its_stream() && self.audio.finished()
    }

    pub(crate) fn withdraw(&mut self) -> Option<Effect> {
        self.audio.end(StreamEnd::Gone);
        self.producer.withdraw()
    }

    pub(crate) fn leave_vehicle_format(&mut self) -> Option<Effect> {
        if self.producer.plays_on_in_a_new_vehicle_format() {
            return None;
        }
        self.withdraw()
    }

    pub(crate) fn layer_taken_back(&self) -> Option<MixLayer> {
        let SourceAudio::Open(stream) = &self.audio else {
            return None;
        };
        (self.producer.takes_free_layer_back() && stream.state() == Play::Playing)
            .then(|| stream.layer())
    }

    pub(crate) const fn open_stream(&mut self) -> Option<&mut Stream<R, C>> {
        match &mut self.audio {
            SourceAudio::Open(stream) => Some(stream),
            SourceAudio::Idle | SourceAudio::Opening(_) => None,
        }
    }

    pub(crate) fn end_stream(&mut self, stream: StreamId, end: StreamEnd) {
        if self.open_stream().is_some_and(|open| open.id() == stream) {
            self.audio.end(end);
        }
    }

    pub(crate) fn report_capture_activity(
        &mut self,
        stream: StreamId,
        active: bool,
        now: Duration,
    ) -> Result<bool, StreamFault<C::Error>> {
        let (SourceAudio::Open(open), Producer::Device(DeviceProducer::Capture(capture))) =
            (&mut self.audio, &mut self.producer)
        else {
            return Ok(false);
        };
        if open.id() != stream {
            return Ok(false);
        }
        if active {
            capture.activate(open, now)
        } else {
            capture.deactivate(open).map(|()| false)
        }
    }

    pub(crate) fn follow_mix(
        &mut self,
        started: Option<(&Mix, VehicleFormat)>,
        held: Held,
        now: Duration,
    ) -> Result<(), StreamFault<C::Error>> {
        let SourceAudio::Open(stream) = &mut self.audio else {
            return Ok(());
        };
        let Some((_, vehicle)) = started.filter(|(mix, _)| mix.bus(stream.id()).is_some()) else {
            stream.stop(now, held);
            return Ok(());
        };
        if !stream.joined() {
            self.producer.join(stream, vehicle, now)?;
        }
        stream.start();
        Ok(())
    }
}

impl<R: StreamRing, C: Converter> SourceAudio<R, C> {
    pub(crate) const fn wants_focus(&self) -> bool {
        match self {
            Self::Idle => false,
            Self::Opening(_) => true,
            Self::Open(stream) => !matches!(stream.state(), Play::Drained),
        }
    }

    const fn finished(&self) -> bool {
        match self {
            Self::Idle => true,
            Self::Opening(_) => false,
            Self::Open(stream) => stream.finished(),
        }
    }

    pub(crate) fn playing(&self) -> Option<PlayingStream> {
        self.open()
            .filter(|stream| stream.state() == Play::Playing)
            .map(playing_stream)
    }

    pub(crate) fn fading_out_in(&self, layer: MixLayer) -> Option<PlayingStream> {
        self.open()
            .filter(|stream| stream.layer() == layer && stream.fades_out())
            .map(playing_stream)
    }

    pub(crate) fn cross_out_if_sounding(&mut self) -> bool {
        match self {
            Self::Open(stream) => stream.cross_out_if_sounding(),
            Self::Idle | Self::Opening(_) => false,
        }
    }

    pub(crate) fn cross_in(&mut self, replacing: bool) {
        if let Self::Open(stream) = self {
            stream.cross_in(replacing);
        }
    }

    fn open(&self) -> Option<&Stream<R, C>> {
        match self {
            Self::Open(stream) => Some(stream),
            Self::Idle | Self::Opening(_) => None,
        }
    }

    pub(crate) fn take_ring(&mut self, stream: StreamId, memory: R, now: Duration) -> Option<R> {
        match mem::replace(self, Self::Idle) {
            Self::Opening(opening) if opening.stream == stream => {
                *self = Self::Open(Box::new(Stream::new(
                    stream,
                    opening.layer,
                    memory,
                    opening.segment,
                    opening.vehicle,
                    now,
                )));
                None
            }
            Self::Open(mut open) if open.id() == stream => {
                open.arrive(memory);
                *self = Self::Open(open);
                None
            }
            other => {
                *self = other;
                Some(memory)
            }
        }
    }

    pub(crate) fn end(&mut self, end: StreamEnd) {
        if let Self::Open(stream) = mem::replace(self, Self::Idle) {
            stream.end(end);
        }
    }
}

fn playing_stream<R: StreamRing, C: Converter>(stream: &Stream<R, C>) -> PlayingStream {
    PlayingStream {
        id: stream.id(),
        format: stream.format(),
    }
}

impl<R: StreamRing> SourceRing<R> {
    fn ring(&self) -> &dyn StreamRing {
        match &self.0 {
            ProducerRing::HostedApp(ring) => ring,
            ProducerRing::Capture(ring) => ring,
            ProducerRing::DeviceOutput(ring) => &**ring,
        }
    }

    fn ring_mut(&mut self) -> &mut dyn StreamRing {
        match &mut self.0 {
            ProducerRing::HostedApp(ring) => ring,
            ProducerRing::Capture(ring) => ring,
            ProducerRing::DeviceOutput(ring) => &mut **ring,
        }
    }
}

impl<R: StreamRing> StreamRing for SourceRing<R> {
    fn capacity(&self) -> NonZeroU64 {
        self.ring().capacity()
    }

    fn write_position(&mut self) -> Result<Position, Malformed> {
        self.ring_mut().write_position()
    }

    fn moved_at(&self) -> Result<Option<Position>, Malformed> {
        self.ring().moved_at()
    }

    fn copy(&self, offset: u64, count: u64, into: &mut Vec<u8>) -> Result<(), OutsideRing> {
        self.ring().copy(offset, count, into)
    }

    fn publish_read(&mut self, position: Position) {
        self.ring_mut().publish_read(position);
    }

    fn publish_played(&mut self, played: &Played) {
        self.ring_mut().publish_played(played);
    }

    fn end(&mut self, end: StreamEnd) {
        self.ring_mut().end(end);
    }

    fn gain(&self) -> Result<Gain, Malformed> {
        self.ring().gain()
    }
}
