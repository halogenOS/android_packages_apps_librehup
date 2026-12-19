// SPDX-License-Identifier: GPL-3.0-only
use std::collections::{BTreeMap, BTreeSet};

use librehup_aap_protocol::Outbox;

use crate::wire;
use crate::{Event, Position, TouchAction, TouchDrop, VideoGeometry};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Action {
    Down,
    Up,
    Move,
    Cancel,
    PointerDown,
    PointerUp,
    Unknown(i32),
}

impl From<Option<i32>> for Action {
    fn from(action: Option<i32>) -> Self {
        match action.unwrap_or(0) {
            0 => Self::Down,
            1 => Self::Up,
            2 => Self::Move,
            3 => Self::Cancel,
            5 => Self::PointerDown,
            6 => Self::PointerUp,
            other => Self::Unknown(other),
        }
    }
}

#[derive(Clone, Copy)]
struct MappedPointer {
    id: u32,
    position: Position,
}

struct ReportPointers {
    all: Vec<MappedPointer>,
    acting: MappedPointer,
    index: usize,
}

impl ReportPointers {
    fn map(touch: &wire::TouchEvent, video: Option<VideoGeometry>) -> Result<Self, TouchDrop> {
        let video = video.ok_or(TouchDrop::NoVideo)?;
        if touch.pointers.is_empty() {
            return Err(TouchDrop::Empty);
        }
        let mut ids = BTreeSet::new();
        let all = touch
            .pointers
            .iter()
            .map(|pointer| {
                if !ids.insert(pointer.id) {
                    return Err(TouchDrop::DuplicatePointer);
                }
                let position = video
                    .position(pointer.x, pointer.y)
                    .ok_or(TouchDrop::OutOfRange)?;
                Ok(MappedPointer {
                    id: pointer.id,
                    position,
                })
            })
            .collect::<Result<Vec<_>, TouchDrop>>()?;
        let index = usize::try_from(touch.index.unwrap_or_default())
            .map_err(|_| TouchDrop::UnknownPointer)?;
        let acting = *all.get(index).ok_or(TouchDrop::UnknownPointer)?;
        Ok(Self { all, acting, index })
    }

    fn others(&self) -> impl Iterator<Item = &MappedPointer> {
        self.all
            .iter()
            .enumerate()
            .filter(|(index, _)| *index != self.index)
            .map(|(_, pointer)| pointer)
    }
}

enum Verdict {
    Down(MappedPointer),
    PointerDown(MappedPointer),
    Move(Vec<MappedPointer>),
    PointerUp(MappedPointer),
    Up(MappedPointer),
    Cancel,
    Drop(TouchDrop),
}

#[derive(Default)]
pub(super) struct PointerTracker {
    down: BTreeMap<u32, MappedPointer>,
}

impl PointerTracker {
    pub(super) fn cancel(&mut self, out: &mut Outbox<Event>) {
        for pointer in std::mem::take(&mut self.down).into_values() {
            emit(TouchAction::Cancel, pointer, out);
        }
    }

    pub(super) fn drop(&mut self, reason: TouchDrop, out: &mut Outbox<Event>) {
        self.cancel(out);
        out.emit(Event::TouchDropped(reason));
    }

    pub(super) fn report(
        &mut self,
        touch: &wire::TouchEvent,
        video: Option<VideoGeometry>,
        out: &mut Outbox<Event>,
    ) {
        let verdict = self.verdict(Action::from(touch.action), touch, video);
        if matches!(
            verdict,
            Verdict::Down(_) | Verdict::Cancel | Verdict::Drop(_)
        ) {
            self.cancel(out);
        }
        match verdict {
            Verdict::Down(pointer) => {
                let _previous = self.down.insert(pointer.id, pointer);
                emit(TouchAction::Down, pointer, out);
            }
            Verdict::PointerDown(pointer) => {
                let _previous = self.down.insert(pointer.id, pointer);
                emit(TouchAction::PointerDown, pointer, out);
            }
            Verdict::Move(pointers) => {
                for pointer in pointers {
                    self.update(pointer);
                    emit(TouchAction::Move, pointer, out);
                }
            }
            Verdict::PointerUp(pointer) => {
                let _removed = self.down.remove(&pointer.id);
                emit(TouchAction::PointerUp, pointer, out);
            }
            Verdict::Up(pointer) => {
                let _removed = self.down.remove(&pointer.id);
                emit(TouchAction::Up, pointer, out);
                self.cancel(out);
            }
            Verdict::Cancel => {}
            Verdict::Drop(reason) => out.emit(Event::TouchDropped(reason)),
        }
    }

    fn verdict(
        &self,
        action: Action,
        touch: &wire::TouchEvent,
        video: Option<VideoGeometry>,
    ) -> Verdict {
        let pointers = || ReportPointers::map(touch, video);
        let delivered = match action {
            Action::Cancel => return Verdict::Cancel,
            Action::Unknown(action) => return Verdict::Drop(TouchDrop::UnknownAction(action)),
            Action::Down => pointers().map(|pointers| Verdict::Down(pointers.acting)),
            Action::PointerDown => pointers().and_then(|pointers| {
                if self.down.is_empty() {
                    return Err(TouchDrop::UnknownPointer);
                }
                self.known(pointers.others())?;
                if self.down.contains_key(&pointers.acting.id) {
                    return Err(TouchDrop::AlreadyDown);
                }
                Ok(Verdict::PointerDown(pointers.acting))
            }),
            Action::Move => pointers().and_then(|pointers| {
                self.known(&pointers.all)?;
                Ok(Verdict::Move(pointers.all))
            }),
            Action::PointerUp => pointers().and_then(|pointers| {
                self.known(&pointers.all)?;
                Ok(if self.down.len() == 1 {
                    Verdict::Up(pointers.acting)
                } else {
                    Verdict::PointerUp(pointers.acting)
                })
            }),
            Action::Up => pointers().and_then(|pointers| {
                self.known(&pointers.all)?;
                Ok(Verdict::Up(pointers.acting))
            }),
        };
        delivered.unwrap_or_else(Verdict::Drop)
    }

    fn known<'a>(
        &self,
        pointers: impl IntoIterator<Item = &'a MappedPointer>,
    ) -> Result<(), TouchDrop> {
        pointers
            .into_iter()
            .all(|pointer| self.down.contains_key(&pointer.id))
            .then_some(())
            .ok_or(TouchDrop::UnknownPointer)
    }

    fn update(&mut self, pointer: MappedPointer) {
        if let Some(down) = self.down.get_mut(&pointer.id) {
            *down = pointer;
        }
    }
}

fn emit(action: TouchAction, pointer: MappedPointer, out: &mut Outbox<Event>) {
    out.emit(Event::Pointer(crate::PointerEvent {
        action,
        pointer_id: pointer.id,
        position: pointer.position,
    }));
}
