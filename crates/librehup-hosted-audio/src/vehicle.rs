// SPDX-License-Identifier: GPL-3.0-only
use std::mem;
use std::num::NonZeroU32;
use std::time::Duration;

use librehup_audio_mix::{Bus, Mixer, VehicleSamples};

use crate::pacer::Pacer;
use crate::{Effect, PcmFormat, StreamId, VehicleAudioCommand, VehicleFormat, VehicleFormats};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VehicleFocus {
    Gain,
    Duck,
    Transient,
    Lost,
}

impl VehicleFocus {
    const fn plays(self) -> bool {
        matches!(self, Self::Gain | Self::Duck)
    }

    pub(crate) const fn lowered(self) -> Self {
        match self {
            Self::Gain | Self::Duck => Self::Duck,
            Self::Transient | Self::Lost => self,
        }
    }
}

pub(crate) struct Vehicle {
    formats: VehicleFormats,
    credit: NonZeroU32,
    outstanding: u32,
    focus: Option<VehicleFocus>,
    requested: bool,
    run: Run,
}

enum Run {
    Stopped,
    Started(Box<Started>),
    Draining {
        started: Box<Started>,
        to: VehicleFormat,
        mix: Mix,
    },
}

struct Started {
    format: VehicleFormat,
    mix: Mix,
    pacer: Pacer,
    mixer: Mixer,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Mix {
    foreground: Vec<StreamId>,
    background: Vec<StreamId>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct PlayingStream {
    pub(crate) id: StreamId,
    pub(crate) format: PcmFormat,
}

pub(crate) struct Playing {
    mix: Mix,
    main: PcmFormat,
}

pub(crate) struct LayerStreams {
    pub(crate) playing: Vec<PlayingStream>,
    pub(crate) fading: Vec<PlayingStream>,
}

impl Playing {
    pub(crate) fn of_layers(foreground: LayerStreams, background: LayerStreams) -> Option<Self> {
        let main = foreground
            .playing
            .first()
            .or_else(|| background.playing.first())
            .or_else(|| foreground.fading.first())
            .or_else(|| background.fading.first())?
            .format;
        let ids = |layer: LayerStreams| {
            (layer.playing.into_iter().chain(layer.fading))
                .map(|stream| stream.id)
                .collect()
        };
        Some(Self {
            mix: Mix {
                foreground: ids(foreground),
                background: ids(background),
            },
            main,
        })
    }
}

impl Mix {
    pub(crate) fn bus(&self, stream: StreamId) -> Option<Bus> {
        if self.foreground.contains(&stream) {
            Some(Bus::Foreground)
        } else {
            self.background.contains(&stream).then_some(Bus::Background)
        }
    }
}

impl Started {
    fn new(format: VehicleFormat, mix: Mix, now: Duration) -> Box<Self> {
        Box::new(Self {
            format,
            mix,
            pacer: Pacer::new(now),
            mixer: Mixer::new(format),
        })
    }
}

impl Vehicle {
    pub(crate) const fn new(formats: VehicleFormats, credit: NonZeroU32) -> Self {
        Self {
            formats,
            credit,
            outstanding: 0,
            focus: None,
            requested: false,
            run: Run::Stopped,
        }
    }

    pub(crate) fn richest_format(&self) -> VehicleFormat {
        self.formats.richest()
    }

    pub(crate) fn format_for(&self, stream: PcmFormat) -> VehicleFormat {
        match &self.run {
            Run::Started(started) => started.format,
            Run::Draining { to, .. } => *to,
            Run::Stopped => self.formats.cleanest_for(stream),
        }
    }

    pub(crate) const fn credit(&self) -> NonZeroU32 {
        self.credit
    }

    pub(crate) fn held_focus(&self) -> Option<VehicleFocus> {
        self.focus.filter(|focus| *focus != VehicleFocus::Lost)
    }

    pub(crate) fn focus_taken_by_vehicle(&self) -> bool {
        self.focus == Some(VehicleFocus::Lost)
    }

    pub(crate) fn started(&self) -> Option<(&Mix, VehicleFormat)> {
        match &self.run {
            Run::Started(started) => Some((&started.mix, started.format)),
            Run::Stopped | Run::Draining { .. } => None,
        }
    }

    pub(crate) const fn plays_sent_packets(&self) -> bool {
        matches!(self.run, Run::Started(_) | Run::Draining { .. })
    }

    pub(crate) fn next_slot(&self) -> Option<Duration> {
        match &self.run {
            Run::Started(started) => Some(started.pacer.next_slot(started.format.sample_rate())),
            Run::Stopped | Run::Draining { .. } => None,
        }
    }

    pub(crate) fn pacer<'a>(
        &'a mut self,
        effects: &'a mut Vec<Effect>,
    ) -> Option<(&'a Mix, &'a mut Pacer, Sender<'a>)> {
        let Run::Started(started) = &mut self.run else {
            return None;
        };
        let Started {
            format,
            mix,
            pacer,
            mixer,
        } = &mut **started;
        let sender = Sender {
            format: *format,
            credit: self.credit,
            outstanding: &mut self.outstanding,
            ducked: self.focus == Some(VehicleFocus::Duck),
            mixer,
            effects,
        };
        Some((mix, pacer, sender))
    }

    pub(crate) fn plays(&self) -> bool {
        self.focus.is_some_and(VehicleFocus::plays)
    }

    pub(crate) const fn requested(&self) -> bool {
        self.requested
    }

    pub(crate) const fn focus_changed(&mut self, focus: VehicleFocus) {
        self.focus = Some(focus);
    }

    pub(crate) fn forget_loss(&mut self) {
        self.focus = self.held_focus();
    }

    pub(crate) fn returned(&mut self, packets: u32, now: Duration, effects: &mut Vec<Effect>) {
        self.outstanding = self.outstanding.saturating_sub(packets);
        self.restart_once_drained(now, effects);
    }

    pub(crate) fn steer(
        &mut self,
        wants_focus: bool,
        playing: Option<Playing>,
        now: Duration,
        effects: &mut Vec<Effect>,
    ) {
        let playing = playing.filter(|_| self.plays());
        let mut command = |command| effects.push(Effect::Vehicle(command));
        let draining = matches!(self.run, Run::Draining { .. });
        let (run, starts) = match (mem::replace(&mut self.run, Run::Stopped), playing) {
            (Run::Started(mut started) | Run::Draining { mut started, .. }, Some(playing)) => {
                let to = self
                    .formats
                    .cleanest_moving_up(playing.main, started.format);
                if to == started.format {
                    if draining {
                        started.pacer.resume(now, started.format.sample_rate());
                    }
                    started.mix = playing.mix;
                    (Run::Started(started), None)
                } else {
                    let mix = playing.mix;
                    (Run::Draining { started, to, mix }, None)
                }
            }
            (Run::Started(_) | Run::Draining { .. }, None) => {
                command(VehicleAudioCommand::Stop);
                (Run::Stopped, None)
            }
            (Run::Stopped, starts) => (Run::Stopped, starts),
        };
        self.run = run;
        if self.requested && !wants_focus {
            self.requested = false;
            self.focus = self.focus.filter(|focus| *focus == VehicleFocus::Lost);
            command(VehicleAudioCommand::ReleaseFocus);
        }
        if !self.requested && wants_focus {
            self.requested = true;
            command(VehicleAudioCommand::RequestFocus);
        }
        if let Some(playing) = starts {
            let format = self.formats.cleanest_for(playing.main);
            self.run = Run::Started(Started::new(format, playing.mix, now));
            command(VehicleAudioCommand::Start(format));
        }
        self.restart_once_drained(now, effects);
    }

    fn restart_once_drained(&mut self, now: Duration, effects: &mut Vec<Effect>) {
        if self.outstanding > 0 {
            return;
        }
        self.run = match mem::replace(&mut self.run, Run::Stopped) {
            Run::Draining { to, mix, .. } => {
                effects.push(Effect::Vehicle(VehicleAudioCommand::Stop));
                effects.push(Effect::Vehicle(VehicleAudioCommand::Start(to)));
                Run::Started(Started::new(to, mix, now))
            }
            run => run,
        };
    }
}

pub(crate) struct Sender<'a> {
    format: VehicleFormat,
    credit: NonZeroU32,
    outstanding: &'a mut u32,
    ducked: bool,
    mixer: &'a mut Mixer,
    effects: &'a mut Vec<Effect>,
}

impl Sender<'_> {
    pub(crate) const fn format(&self) -> VehicleFormat {
        self.format
    }

    pub(crate) const fn has_credit(&self) -> bool {
        *self.outstanding < self.credit.get()
    }

    pub(crate) fn send(&mut self, timestamp: Duration, parts: &[(&VehicleSamples, Bus)]) {
        let bytes = match parts {
            [(VehicleSamples::Untouched(bytes), _)] if !self.ducked && self.mixer.at_rest() => {
                bytes.clone()
            }
            _ => self.mixer.mix(parts, self.ducked),
        };
        *self.outstanding = self.outstanding.saturating_add(1);
        self.effects
            .push(Effect::Vehicle(VehicleAudioCommand::Frame {
                timestamp,
                bytes,
            }));
    }
}
