// SPDX-License-Identifier: GPL-3.0-only
mod constants;
mod mapping;

use std::sync::atomic::AtomicI64;

pub use mapping::{RingMapError, RingMapping};

use crate::Field;

pub const HEADER_BYTES: u16 = constants::HEADER_BYTES;
const HEADER_LENGTH: usize = widen_to_usize(HEADER_BYTES);

const fn widen_to_usize(value: u16) -> usize {
    let [low, high] = value.to_le_bytes();
    let mut bytes = [0; size_of::<usize>()];
    bytes[0] = low;
    bytes[1] = high;
    usize::from_le_bytes(bytes)
}

const fn checked(offset: usize) -> usize {
    assert!(
        offset.is_multiple_of(align_of::<AtomicI64>())
            && offset + size_of::<AtomicI64>() <= HEADER_LENGTH
    );
    offset
}

impl Field {
    const fn offset(self) -> usize {
        match self {
            Self::Capacity => const { checked(constants::CAPACITY_OFFSET) },
            Self::WritePosition => const { checked(constants::WRITE_POSITION_OFFSET) },
            Self::MovedAt => const { checked(constants::MOVED_AT_OFFSET) },
            Self::ReadPosition => const { checked(constants::READ_POSITION_OFFSET) },
            Self::State => const { checked(constants::STATE_OFFSET) },
            Self::Sequence => const { checked(constants::SEQUENCE_OFFSET) },
            Self::Generation => const { checked(constants::GENERATION_OFFSET) },
            Self::PlayedPosition => const { checked(constants::PLAYED_POSITION_OFFSET) },
            Self::PlayedTime => const { checked(constants::PLAYED_TIME_OFFSET) },
            Self::Advancing => const { checked(constants::ADVANCING_OFFSET) },
            Self::Underruns => const { checked(constants::UNDERRUNS_OFFSET) },
        }
    }
}
