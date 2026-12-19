// SPDX-License-Identifier: GPL-3.0-only
use std::convert::Infallible;
use std::fmt::Debug;
use std::marker::PhantomData;

use librehup_aap_protocol::{Service, ServiceAdapter};
use librehup_aap_registry::{Command, CommandKind, Event, ServiceCommand, ServiceEvent};

use crate::{AudioCommand, AudioEvent, AudioSink, AudioSinkKind};

pub trait SinkKind: Debug + Send + Sync + 'static {
    const SERVICE: &'static str;
}

#[derive(Debug)]
pub enum MediaAudio {}

#[derive(Debug)]
pub enum GuidanceAudio {}

#[derive(Debug)]
pub enum SystemAudio {}

impl SinkKind for MediaAudio {
    const SERVICE: &'static str = "media audio sink";
}

impl SinkKind for GuidanceAudio {
    const SERVICE: &'static str = "guidance audio sink";
}

impl SinkKind for SystemAudio {
    const SERVICE: &'static str = "system audio sink";
}

#[derive(Debug)]
pub struct AudioSinkCommand<K> {
    pub command: AudioCommand,
    sink: PhantomData<fn() -> K>,
}

impl<K> AudioSinkCommand<K> {
    #[must_use]
    pub const fn new(command: AudioCommand) -> Self {
        Self {
            command,
            sink: PhantomData,
        }
    }
}

impl<K: SinkKind> ServiceCommand for AudioSinkCommand<K> {
    const SERVICE: &'static str = K::SERVICE;
}

#[derive(Debug)]
pub struct AudioSinkEvent<K> {
    pub event: AudioEvent,
    sink: PhantomData<fn() -> K>,
}

impl<K> AudioSinkEvent<K> {
    #[must_use]
    pub const fn new(event: AudioEvent) -> Self {
        Self {
            event,
            sink: PhantomData,
        }
    }
}

impl<K: SinkKind> ServiceEvent for AudioSinkEvent<K> {}

impl AudioSinkKind {
    #[must_use]
    pub fn command(self, command: AudioCommand) -> Command {
        match self {
            Self::Media => Command::new(AudioSinkCommand::<MediaAudio>::new(command)),
            Self::Guidance => Command::new(AudioSinkCommand::<GuidanceAudio>::new(command)),
            Self::System => Command::new(AudioSinkCommand::<SystemAudio>::new(command)),
        }
    }

    #[must_use]
    pub fn event(self, event: &Event) -> Option<&AudioEvent> {
        match self {
            Self::Media => sink_event::<MediaAudio>(event),
            Self::Guidance => sink_event::<GuidanceAudio>(event),
            Self::System => sink_event::<SystemAudio>(event),
        }
    }

    pub(crate) fn command_kind(self) -> CommandKind {
        match self {
            Self::Media => CommandKind::of::<AudioSinkCommand<MediaAudio>>(),
            Self::Guidance => CommandKind::of::<AudioSinkCommand<GuidanceAudio>>(),
            Self::System => CommandKind::of::<AudioSinkCommand<SystemAudio>>(),
        }
    }
}

fn sink_event<K: SinkKind>(event: &Event) -> Option<&AudioEvent> {
    event
        .get::<AudioSinkEvent<K>>()
        .map(|sink_event| &sink_event.event)
}

pub(crate) fn typed_sink<K: SinkKind>(
    sink: AudioSink,
) -> impl Service<Command = AudioSinkCommand<K>, Event = AudioSinkEvent<K>, Error = Infallible> {
    ServiceAdapter::new(
        sink,
        |command: AudioSinkCommand<K>| Some(command.command),
        AudioSinkEvent::new,
        |never: Infallible| never,
    )
}
