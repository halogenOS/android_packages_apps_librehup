// SPDX-License-Identifier: GPL-3.0-only
use std::mem;

use crate::{ContractBreach, Gain, Malformed, Played, Position, RingSize, StreamEnd, StreamRing};

#[cfg(test)]
mod tests;

fn holding(
    ring: &impl StreamRing,
    from: Position,
    position: Position,
) -> Result<Position, ContractBreach> {
    position
        .since(from)
        .filter(|queued| *queued <= ring.capacity().get())
        .map(|_| position)
        .ok_or(ContractBreach::WritePosition {
            from,
            written: position,
        })
}

fn copy_wrapped(
    ring: &impl StreamRing,
    from: Position,
    count: u64,
    into: &mut Vec<u8>,
) -> Result<(), ContractBreach> {
    let capacity = ring.capacity().get();
    let offset = from.bytes() % capacity;
    let first = count.min(capacity - offset);
    ring.copy(offset, first, into)?;
    ring.copy(0, count - first, into)?;
    Ok(())
}

pub(crate) struct Rings<R> {
    in_use: R,
    next: Next<R>,
}

enum Next<R> {
    Uncollected,
    Collected,
    Requested,
    Arrived(R),
}

impl<R: StreamRing> Rings<R> {
    pub(crate) const fn new(memory: R) -> Self {
        Self {
            in_use: memory,
            next: Next::Uncollected,
        }
    }

    pub(crate) fn write_position(&mut self, cursor: Position) -> Result<Position, ContractBreach> {
        let moved_at = self.moved()?.map(|(_, moved_at)| moved_at);
        let stopped = self.in_use.write_position()?;
        let (Some(moved_at), Next::Arrived(next)) = (moved_at, &mut self.next) else {
            return holding(&self.in_use, cursor, stopped);
        };
        if moved_at != stopped {
            return Err(ContractBreach::MovedElsewhere { stopped, moved_at });
        }
        let moved_at = holding(&self.in_use, cursor, moved_at)?;
        let written = next.write_position()?;
        holding(next, cursor.max(moved_at), written)
    }

    pub(crate) fn copy(
        &self,
        from: Position,
        count: u64,
        into: &mut Vec<u8>,
    ) -> Result<(), ContractBreach> {
        let Some((next, moved_at)) = self.moved()? else {
            return copy_wrapped(&self.in_use, from, count, into);
        };
        let before = moved_at.since(from).unwrap_or(0).min(count);
        copy_wrapped(&self.in_use, from, before, into)?;
        copy_wrapped(next, from.after(before), count - before, into)
    }

    pub(crate) fn settle(&mut self, cursor: Position) -> Result<(), ContractBreach> {
        let reached = self
            .moved()?
            .is_some_and(|(_, moved_at)| moved_at <= cursor);
        if reached && let Next::Arrived(next) = mem::replace(&mut self.next, Next::Collected) {
            self.in_use = next;
        }
        Ok(())
    }

    pub(crate) fn collect(&mut self) {
        if matches!(self.next, Next::Uncollected) {
            self.next = Next::Collected;
        }
    }

    pub(crate) fn resizable(&self) -> Option<RingSize> {
        match self.next {
            Next::Collected => Some(RingSize::of_capacity(self.in_use.capacity())),
            Next::Uncollected | Next::Requested | Next::Arrived(_) => None,
        }
    }

    pub(crate) fn request(&mut self) {
        self.next = Next::Requested;
    }

    pub(crate) fn arrive(&mut self, mut memory: R, cursor: Position, played: &Played) {
        if matches!(self.next, Next::Requested) {
            memory.publish_read(cursor);
            memory.publish_played(played);
            self.next = Next::Arrived(memory);
        } else {
            memory.end(StreamEnd::Gone);
        }
    }

    pub(crate) fn publish_read(&mut self, position: Position) {
        self.each(|memory| memory.publish_read(position));
    }

    pub(crate) fn publish_played(&mut self, played: &Played) {
        self.each(|memory| memory.publish_played(played));
    }

    pub(crate) fn end(&mut self, end: StreamEnd) {
        self.each(|memory| memory.end(end));
    }

    pub(crate) fn gain(&self) -> Result<Gain, Malformed> {
        self.in_use.gain()
    }

    fn each(&mut self, mut publish: impl FnMut(&mut R)) {
        publish(&mut self.in_use);
        if let Next::Arrived(next) = &mut self.next {
            publish(next);
        }
    }

    fn moved(&self) -> Result<Option<(&R, Position)>, ContractBreach> {
        match &self.next {
            Next::Arrived(next) => Ok(next.moved_at()?.map(|moved_at| (next, moved_at))),
            Next::Uncollected | Next::Collected | Next::Requested => Ok(None),
        }
    }
}
