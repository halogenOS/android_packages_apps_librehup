// SPDX-License-Identifier: GPL-3.0-only
use std::sync::atomic::{Ordering, fence};

use crate::{Field, SharedRing};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PlayedBlock {
    pub generation: i64,
    pub position: i64,
    pub time_nanos: i64,
    pub advancing: bool,
    pub underruns: i64,
}

impl PlayedBlock {
    #[must_use]
    pub fn read(ring: &impl SharedRing) -> Option<Self> {
        let load = |field| ring.field(field).load(Ordering::Relaxed);
        let before = ring.field(Field::Sequence).load(Ordering::Acquire);
        let block = Self {
            generation: load(Field::Generation),
            position: load(Field::PlayedPosition),
            time_nanos: load(Field::PlayedTime),
            advancing: load(Field::Advancing) == ADVANCING,
            underruns: load(Field::Underruns),
        };
        fence(Ordering::Acquire);
        (before % 2 == 0 && load(Field::Sequence) == before).then_some(block)
    }
}

const ADVANCING: i64 = 1;

#[derive(Debug, Default)]
pub struct PlayedWriter {
    sequence: i64,
}

impl PlayedWriter {
    pub fn publish(&mut self, ring: &impl SharedRing, block: &PlayedBlock) {
        let store = |field, value| ring.field(field).store(value, Ordering::Relaxed);
        self.sequence = self.sequence.wrapping_add(1);
        store(Field::Sequence, self.sequence);
        fence(Ordering::Release);
        store(Field::Generation, block.generation);
        store(Field::PlayedPosition, block.position);
        store(Field::PlayedTime, block.time_nanos);
        store(
            Field::Advancing,
            if block.advancing { ADVANCING } else { 0 },
        );
        store(Field::Underruns, block.underruns);
        self.sequence = self.sequence.wrapping_add(1);
        ring.store(Field::Sequence, self.sequence);
    }
}

#[cfg(test)]
mod tests {
    use super::{PlayedBlock, PlayedWriter};
    use crate::test_support::MemoryRing;
    use crate::{Field, SharedRing};

    const PLAYED: PlayedBlock = PlayedBlock {
        generation: 2,
        position: 480,
        time_nanos: 9_000,
        advancing: true,
        underruns: 1,
    };

    #[test]
    fn reads_the_published_block() {
        let ring = MemoryRing::new(16);
        let mut writer = PlayedWriter::default();
        writer.publish(&ring, &PLAYED);
        writer.publish(
            &ring,
            &PlayedBlock {
                advancing: false,
                ..PLAYED
            },
        );
        assert_eq!(
            PlayedBlock::read(&ring),
            Some(PlayedBlock {
                advancing: false,
                ..PLAYED
            })
        );
    }

    #[test]
    fn reads_nothing_while_the_sequence_is_odd() {
        let ring = MemoryRing::new(16);
        PlayedWriter::default().publish(&ring, &PLAYED);
        ring.store(Field::Sequence, 3);
        assert_eq!(PlayedBlock::read(&ring), None);
    }
}
