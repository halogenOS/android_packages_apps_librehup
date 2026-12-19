// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::num::{NonZeroU64, TryFromIntError};

use jni::Env;
use jni::objects::JObject;
use librehup_audio_ring::{Field, PlayedBlock, PlayedWriter, RingMapping, SharedRing};
use librehup_hosted_audio::{Malformed, OutsideRing, Played, Position, StreamEnd, StreamRing};

use crate::aosp::{codes, constants};

const NOT_MOVED: i64 = -1;

pub struct MappedRing {
    memory: RingMapping,
    played: PlayedWriter,
}

impl MappedRing {
    pub(crate) fn map(env: &Env<'_>, memory: &JObject<'_>) -> Result<Self, RingMapError> {
        let memory = RingMapping::map(env, memory).map_err(RingMapError::Map)?;
        let capacity = i64::try_from(memory.ring_bytes().get()).map_err(RingMapError::Capacity)?;
        memory.store(Field::Capacity, capacity);
        memory.store(Field::MovedAt, NOT_MOVED);
        memory.store(Field::State, constants::STATE_OPEN);
        Ok(Self {
            memory,
            played: PlayedWriter::default(),
        })
    }
}

impl StreamRing for MappedRing {
    fn capacity(&self) -> NonZeroU64 {
        self.memory.ring_bytes()
    }

    fn write_position(&mut self) -> Result<Position, Malformed> {
        Position::try_from(self.memory.load(Field::WritePosition))
    }

    fn moved_at(&self) -> Result<Option<Position>, Malformed> {
        Some(self.memory.load(Field::MovedAt))
            .filter(|moved_at| *moved_at != NOT_MOVED)
            .map(Position::try_from)
            .transpose()
    }

    fn copy(&self, offset: u64, count: u64, into: &mut Vec<u8>) -> Result<(), OutsideRing> {
        self.memory.copy_from_ring(offset, count, into)
    }

    fn publish_read(&mut self, position: Position) {
        self.memory.store(Field::ReadPosition, position.stored());
    }

    fn publish_played(&mut self, played: &Played) {
        let block = PlayedBlock {
            generation: played.generation.stored(),
            position: played.position.stored(),
            time_nanos: i64::try_from(played.time.as_nanos()).unwrap_or(i64::MAX),
            advancing: played.advancing,
            underruns: played.underruns.stored(),
        };
        self.played.publish(&self.memory, &block);
    }

    fn end(&mut self, end: StreamEnd) {
        self.memory.store(Field::State, codes::state_code(end));
    }
}

#[derive(Debug)]
pub enum RingMapError {
    Map(librehup_audio_ring::RingMapError),
    Capacity(TryFromIntError),
}

impl Display for RingMapError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Map(_) => "cannot map the ring of a hosted app stream",
            Self::Capacity(_) => "the capacity of a ring does not fit the field that stores it",
        })
    }
}

impl StdError for RingMapError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Map(error) => Some(error),
            Self::Capacity(error) => Some(error),
        }
    }
}
