// SPDX-License-Identifier: GPL-3.0-only

use std::num::NonZeroU64;
use std::sync::atomic::AtomicI64;
use std::sync::{Arc, Mutex, MutexGuard};

use crate::shared::sealed::HeaderFields;
use crate::{Field, OutsideRing, SharedRing};

#[derive(Default)]
struct Header {
    capacity: AtomicI64,
    write_position: AtomicI64,
    moved_at: AtomicI64,
    read_position: AtomicI64,
    state: AtomicI64,
    sequence: AtomicI64,
    generation: AtomicI64,
    played_position: AtomicI64,
    played_time: AtomicI64,
    advancing: AtomicI64,
    underruns: AtomicI64,
}

struct Memory {
    header: Header,
    ring_bytes: NonZeroU64,
    ring: Mutex<Vec<u8>>,
}

#[derive(Clone)]
pub struct MemoryRing(Arc<Memory>);

impl MemoryRing {
    /// # Panics
    /// Panics for a ring of zero bytes.
    #[must_use]
    pub fn new(ring_bytes: usize) -> Self {
        Self(Arc::new(Memory {
            header: Header::default(),
            ring_bytes: u64::try_from(ring_bytes)
                .ok()
                .and_then(NonZeroU64::new)
                .unwrap_or_else(|| panic!("a ring of {ring_bytes} bytes has zero bytes of room")),
            ring: Mutex::new(vec![0; ring_bytes]),
        }))
    }

    /// # Panics
    /// Panics when a thread panicked while it copied bytes of the ring.
    #[must_use]
    pub fn bytes(&self) -> Vec<u8> {
        self.lock_ring().clone()
    }

    fn lock_ring(&self) -> MutexGuard<'_, Vec<u8>> {
        self.0
            .ring
            .lock()
            .unwrap_or_else(|_| panic!("the ring is poisoned"))
    }

    fn with_ring(
        &self,
        use_ring: impl FnOnce(&mut Vec<u8>) -> Option<()>,
    ) -> Result<(), OutsideRing> {
        use_ring(&mut self.lock_ring()).ok_or(OutsideRing)
    }
}

fn range(offset: u64, count: usize) -> Option<std::ops::Range<usize>> {
    let start = usize::try_from(offset).ok()?;
    Some(start..start.checked_add(count)?)
}

impl HeaderFields for MemoryRing {
    fn field(&self, field: Field) -> &AtomicI64 {
        let header = &self.0.header;
        match field {
            Field::Capacity => &header.capacity,
            Field::WritePosition => &header.write_position,
            Field::MovedAt => &header.moved_at,
            Field::ReadPosition => &header.read_position,
            Field::State => &header.state,
            Field::Sequence => &header.sequence,
            Field::Generation => &header.generation,
            Field::PlayedPosition => &header.played_position,
            Field::PlayedTime => &header.played_time,
            Field::Advancing => &header.advancing,
            Field::Underruns => &header.underruns,
        }
    }
}

impl SharedRing for MemoryRing {
    fn ring_bytes(&self) -> NonZeroU64 {
        self.0.ring_bytes
    }

    fn copy_into_ring(&self, offset: u64, bytes: &[u8]) -> Result<(), OutsideRing> {
        self.with_ring(|ring| {
            ring.get_mut(range(offset, bytes.len())?)?
                .copy_from_slice(bytes);
            Some(())
        })
    }

    fn copy_from_ring(
        &self,
        offset: u64,
        count: u64,
        into: &mut Vec<u8>,
    ) -> Result<(), OutsideRing> {
        self.with_ring(|ring| {
            into.extend_from_slice(ring.get(range(offset, usize::try_from(count).ok()?)?)?);
            Some(())
        })
    }
}
