// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

mod geometry;
mod gesture;
mod key;
mod registration;
mod vehicle;
mod wire;

use std::convert::Infallible;
use std::time::Duration;

use gesture::PointerTracker;
use librehup_aap_protocol::{ChannelId, Message, Offer, Outbox, Service};
use librehup_aap_registry::{ServiceCommand, ServiceEvent};
use librehup_media_core::MediaAction;

pub use geometry::{GeometryError, Position, Rectangle, Size, VideoGeometry};
pub use key::Key;
pub use registration::{TouchError, TouchRegistration};
pub use vehicle::vehicle_touch;

const INPUT_REPORT: u16 = 0x8001;
const KEY_BINDING_REQUEST: u16 = 0x8002;
const KEY_BINDING_RESPONSE: u16 = 0x8003;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Stage {
    Opening,
    Binding,
    Ready,
    Disabled,
}

pub struct Input {
    keycodes: Vec<i32>,
    stage: Stage,
    video: VideoState,
    pointers: PointerTracker,
}

impl Input {
    #[must_use]
    pub fn select(offers: &[Offer], display_id: u32) -> Option<(ChannelId, Self)> {
        offers.iter().find_map(|offer| {
            let source = wire::select_source(&offer.record)?;
            if source.display_id.unwrap_or_default() != display_id || source.touchscreens.is_empty()
            {
                return None;
            }
            Some((
                offer.channel,
                Self {
                    keycodes: source.keycodes,
                    stage: Stage::Opening,
                    video: VideoState::Stopped,
                    pointers: PointerTracker::default(),
                },
            ))
        })
    }

    fn disable(&mut self, reason: DisabledReason, out: &mut Outbox<Event>) {
        if self.stage == Stage::Disabled {
            return;
        }
        self.pointers.cancel(out);
        self.stage = Stage::Disabled;
        out.emit(Event::Disabled(reason));
    }

    fn report(&mut self, body: &[u8], out: &mut Outbox<Event>) {
        let Ok(report) = wire::report(body) else {
            if self.stage == Stage::Ready {
                self.pointers.drop(TouchDrop::Malformed, out);
            }
            return;
        };
        let bound = self.stage == Stage::Ready;
        for key in report.key.into_iter().flat_map(|event| event.keys) {
            out.emit(Event::Key(KeyEvent {
                key: Key::from(key.keycode),
                down: key.down,
                long_press: key.longpress,
                bound,
            }));
        }
        if let Some(touch) = report.touch {
            if bound {
                self.pointers.report(&touch, self.video.geometry(), out);
            } else {
                self.pointers.drop(TouchDrop::NotReady, out);
            }
        }
    }
}

impl Service for Input {
    type Command = Command;
    type Error = Infallible;
    type Event = Event;

    fn opened(&mut self, _now: Duration, out: &mut Outbox<Event>) -> Result<(), Infallible> {
        if self.stage == Stage::Opening {
            self.stage = Stage::Binding;
            out.send(
                KEY_BINDING_REQUEST,
                wire::key_binding(self.keycodes.clone()),
            );
        }
        Ok(())
    }

    fn refused(&mut self, out: &mut Outbox<Event>) {
        self.disable(DisabledReason::OpenRefused, out);
    }

    fn receive(
        &mut self,
        message: &Message,
        _now: Duration,
        out: &mut Outbox<Event>,
    ) -> Result<(), Infallible> {
        if self.stage == Stage::Disabled {
            return Ok(());
        }
        match (message.id(), self.stage) {
            (KEY_BINDING_RESPONSE, Stage::Binding) => match wire::status(message.body()) {
                Ok(Some(0)) => {
                    self.stage = Stage::Ready;
                    out.emit(Event::Ready);
                }
                Ok(_) => self.disable(DisabledReason::KeyBindingRefused, out),
                Err(_) => self.disable(DisabledReason::MalformedKeyBinding, out),
            },
            (INPUT_REPORT, _) => self.report(message.body(), out),
            _ => {}
        }
        Ok(())
    }

    fn command(
        &mut self,
        command: Command,
        _now: Duration,
        out: &mut Outbox<Event>,
    ) -> Result<(), Infallible> {
        match command {
            Command::Video(state) => {
                self.video = state;
                if self.video == VideoState::Stopped {
                    self.pointers.cancel(out);
                }
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Command {
    Video(VideoState),
}

impl ServiceCommand for Command {
    const SERVICE: &'static str = "touch input";
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VideoState {
    Started(VideoGeometry),
    Stopped,
}

impl VideoState {
    const fn geometry(self) -> Option<VideoGeometry> {
        match self {
            Self::Started(geometry) => Some(geometry),
            Self::Stopped => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Ready,
    Disabled(DisabledReason),
    Key(KeyEvent),
    Pointer(PointerEvent),
    TouchDropped(TouchDrop),
}

impl ServiceEvent for Event {}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct KeyEvent {
    pub key: Key,
    pub down: bool,
    pub long_press: Option<bool>,
    pub bound: bool,
}

impl KeyEvent {
    #[must_use]
    pub const fn released_key(self) -> Option<Key> {
        match self {
            Self {
                key,
                down: false,
                bound: true,
                ..
            } => Some(key),
            _ => None,
        }
    }

    #[must_use]
    pub const fn media_action(self) -> Option<MediaAction> {
        match self.released_key() {
            Some(Key::Media(action)) => Some(action),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointerEvent {
    pub action: TouchAction,
    pub pointer_id: u32,
    pub position: Position,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TouchAction {
    Down,
    PointerDown,
    Move,
    PointerUp,
    Up,
    Cancel,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DisabledReason {
    OpenRefused,
    KeyBindingRefused,
    MalformedKeyBinding,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TouchDrop {
    Malformed,
    NotReady,
    NoVideo,
    Empty,
    UnknownAction(i32),
    UnknownPointer,
    AlreadyDown,
    DuplicatePointer,
    OutOfRange,
}
