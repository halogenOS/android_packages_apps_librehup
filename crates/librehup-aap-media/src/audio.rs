// SPDX-License-Identifier: GPL-3.0-only
use std::convert::Infallible;
use std::num::NonZeroU32;
use std::time::Duration;

use librehup_aap_protocol::{ChannelId, Message, Offer, Outbox, Service};
use prost::Message as _;

use crate::stream::{Configuration, MediaError, Stage, Stream, Writability};
use crate::wire::{AUDIO_UNDERFLOW, AudioConfiguration, CONFIG, Channel, Output, STOP};

const AUDIO_CODEC_PCM: i32 = 1;
const AUDIO_TYPE_GUIDANCE: i32 = 1;
const AUDIO_TYPE_SYSTEM: i32 = 2;
const AUDIO_TYPE_MEDIA: i32 = 3;
const AUDIO_SESSION: i32 = 1;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AudioFormat {
    pub sample_rate: u32,
    pub bit_depth: u32,
    pub channels: u32,
}

impl AudioFormat {
    fn from_wire(format: &AudioConfiguration) -> Option<Self> {
        let format = Self {
            sample_rate: format.sample_rate,
            bit_depth: format.bit_depth,
            channels: format.channels,
        };
        (format.sample_rate != 0
            && matches!(format.bit_depth, 16 | 24)
            && matches!(format.channels, 1 | 2))
        .then_some(format)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AudioSinkKind {
    Media,
    Guidance,
    System,
}

impl AudioSinkKind {
    const fn wire_type(self) -> i32 {
        match self {
            Self::Guidance => AUDIO_TYPE_GUIDANCE,
            Self::System => AUDIO_TYPE_SYSTEM,
            Self::Media => AUDIO_TYPE_MEDIA,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AudioFocus {
    Held,
    Lost,
}

#[derive(Debug)]
pub enum AudioCommand {
    Focus(AudioFocus),
    Start(AudioFormat),
    Stop,
    Frame { timestamp: Duration, bytes: Vec<u8> },
    CodecConfiguration { bytes: Vec<u8> },
}

#[derive(Debug)]
pub enum AudioDisableReason {
    OpenRefused,
    Stream(MediaError),
}

#[derive(Debug)]
pub enum AudioEvent {
    Opened,
    FormatsAccepted {
        formats: Vec<AudioFormat>,
        credit: NonZeroU32,
    },
    WritabilityChanged(Writability),
    PacketNotSent(Writability),
    CreditReturned(u32),
    Underflow,
    Disabled(AudioDisableReason),
}

pub struct AudioSink {
    channel: ChannelId,
    kind: AudioSinkKind,
    output: Output,
    stream: Stream,
    accepted: Vec<(u32, AudioFormat)>,
    focus: bool,
    started_by_producer: bool,
}

impl AudioSink {
    #[must_use]
    pub fn select(offers: &[Offer]) -> Vec<(ChannelId, Self)> {
        let mut selected: Vec<_> = [
            AudioSinkKind::Media,
            AudioSinkKind::Guidance,
            AudioSinkKind::System,
        ]
        .into_iter()
        .filter_map(|kind| Self::select_type(offers, kind))
        .collect();
        selected.sort_by_key(|(channel, _)| channel.number());
        selected.dedup_by_key(|(channel, _)| *channel);
        selected
    }

    #[must_use]
    pub fn select_media(offers: &[Offer]) -> Option<(ChannelId, Self)> {
        Self::select_type(offers, AudioSinkKind::Media)
    }

    fn select_type(offers: &[Offer], kind: AudioSinkKind) -> Option<(ChannelId, Self)> {
        let (channel, output) = offers.iter().find_map(|offer| {
            let output = Channel::decode(offer.record.as_slice()).ok()?.output?;
            (output.codec.unwrap_or(AUDIO_CODEC_PCM) == AUDIO_CODEC_PCM
                && output.audio_type == kind.wire_type()
                && output
                    .audio
                    .iter()
                    .any(|format| AudioFormat::from_wire(format).is_some()))
            .then_some((offer.channel, output))
        })?;
        Some((
            channel,
            Self {
                channel,
                kind,
                output,
                stream: Stream::new(AUDIO_SESSION),
                accepted: Vec::new(),
                focus: false,
                started_by_producer: false,
            },
        ))
    }

    #[must_use]
    pub const fn channel(&self) -> ChannelId {
        self.channel
    }

    #[must_use]
    pub const fn kind(&self) -> AudioSinkKind {
        self.kind
    }

    #[must_use]
    pub fn writability(&self) -> Writability {
        self.stream.writability(self.focus)
    }

    fn emit_writability(&self, before: Writability, out: &mut Outbox<AudioEvent>) {
        let after = self.writability();
        if before != after {
            out.emit(AudioEvent::WritabilityChanged(after));
        }
    }

    fn disable(&mut self, reason: MediaError, out: &mut Outbox<AudioEvent>) {
        let was_writable = self.writability();
        if self.stream.stage() == Stage::Started {
            out.send(STOP, Vec::new());
        }
        self.stream.disable();
        out.close();
        out.emit(AudioEvent::Disabled(AudioDisableReason::Stream(reason)));
        self.emit_writability(was_writable, out);
    }

    fn configure(&mut self, body: &[u8], out: &mut Outbox<AudioEvent>) {
        let (window, indices) = match self.stream.configuration_from(body) {
            Ok(Configuration::Wait) => return,
            Ok(Configuration::Accept { window, indices }) => (window, indices),
            Err(error) => {
                self.disable(error, out);
                return;
            }
        };
        self.accepted = indices
            .iter()
            .filter_map(|&index| {
                let format = self.output.audio.get(usize::try_from(index).ok()?)?;
                Some((index, AudioFormat::from_wire(format)?))
            })
            .collect();
        let Some(&(first, _)) = self.accepted.first() else {
            self.disable(MediaError::NoAcceptedConfiguration, out);
            return;
        };
        self.stream.accept(window, first);
        out.emit(AudioEvent::FormatsAccepted {
            formats: self.accepted.iter().map(|(_, format)| *format).collect(),
            credit: window,
        });
        self.start_if_ready(self.writability(), out);
    }

    fn send(&mut self, timestamp: Option<Duration>, bytes: &[u8], out: &mut Outbox<AudioEvent>) {
        let before = self.writability();
        match self.stream.send_media(self.focus, timestamp, bytes, out) {
            Ok(true) => self.emit_writability(before, out),
            Ok(false) => {
                out.emit(AudioEvent::PacketNotSent(before));
                out.emit(AudioEvent::CreditReturned(1));
            }
            Err(error) => self.disable(error, out),
        }
    }

    fn change_focus(&mut self, focus: AudioFocus, out: &mut Outbox<AudioEvent>) {
        let before = self.writability();
        self.focus = focus == AudioFocus::Held;
        self.start_if_ready(before, out);
    }

    fn start(&mut self, format: AudioFormat, out: &mut Outbox<AudioEvent>) {
        let Some(&(configuration, _)) = self
            .accepted
            .iter()
            .find(|(_, accepted)| *accepted == format)
        else {
            self.disable(MediaError::StartOutsideAcceptedConfigurations, out);
            return;
        };
        let before = self.writability();
        self.stream.start_with(configuration);
        self.started_by_producer = true;
        self.start_if_ready(before, out);
    }

    fn start_if_ready(&mut self, before: Writability, out: &mut Outbox<AudioEvent>) {
        let _started_shows_in_the_writability = self
            .stream
            .start_if_ready(self.focus && self.started_by_producer, out);
        self.emit_writability(before, out);
    }

    fn stop(&mut self, out: &mut Outbox<AudioEvent>) {
        let before = self.writability();
        self.started_by_producer = false;
        match self.stream.stop(out) {
            Ok(unacknowledged) => {
                out.emit(AudioEvent::CreditReturned(unacknowledged));
                self.emit_writability(before, out);
            }
            Err(error) => self.disable(error, out),
        }
    }
}

impl Service for AudioSink {
    type Command = AudioCommand;
    type Error = Infallible;
    type Event = AudioEvent;

    fn opened(&mut self, _now: Duration, out: &mut Outbox<Self::Event>) -> Result<(), Self::Error> {
        match self.stream.opened(AUDIO_CODEC_PCM, out) {
            Ok(()) => out.emit(AudioEvent::Opened),
            Err(error) => self.disable(error, out),
        }
        Ok(())
    }

    fn refused(&mut self, out: &mut Outbox<Self::Event>) {
        self.stream.disable();
        out.emit(AudioEvent::Disabled(AudioDisableReason::OpenRefused));
    }

    fn receive(
        &mut self,
        message: &Message,
        _now: Duration,
        out: &mut Outbox<Self::Event>,
    ) -> Result<(), Self::Error> {
        match message.id() {
            CONFIG => self.configure(message.body(), out),
            id if Stream::is_ack(id) => {
                let before = self.writability();
                match self.stream.acknowledge(message.body()) {
                    Ok(returned) => {
                        out.emit(AudioEvent::CreditReturned(returned));
                        self.emit_writability(before, out);
                    }
                    Err(error) => self.disable(error, out),
                }
            }
            AUDIO_UNDERFLOW => out.emit(AudioEvent::Underflow),
            _ => {}
        }
        Ok(())
    }

    fn command(
        &mut self,
        command: Self::Command,
        _now: Duration,
        out: &mut Outbox<Self::Event>,
    ) -> Result<(), Self::Error> {
        match command {
            AudioCommand::Focus(focus) => self.change_focus(focus, out),
            AudioCommand::Start(format) => self.start(format, out),
            AudioCommand::Stop => self.stop(out),
            AudioCommand::Frame { timestamp, bytes } => self.send(Some(timestamp), &bytes, out),
            AudioCommand::CodecConfiguration { bytes } => self.send(None, &bytes, out),
        }
        Ok(())
    }
}
