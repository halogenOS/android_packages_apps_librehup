// SPDX-License-Identifier: GPL-3.0-only
mod codes;
mod constants;
mod entries;
mod mailbox;
mod memory;
mod parcels;
mod platform;
mod system;

use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::num::TryFromIntError;

use jni::sys::jint;
use librehup_audio_ring::HEADER_BYTES;
use librehup_hosted_audio::{PageSize, RingMemory, RingSize};

pub use mailbox::{AppAudioCall, observe};
pub use memory::{MappedRing, RingMapError};
pub use platform::{AudioCallError, PlatformAudio};
pub use system::system_page_size;

#[must_use]
pub fn ring_memory(page: PageSize) -> RingMemory {
    let largest_memory = u64::from(jint::MAX.unsigned_abs());
    RingMemory::new(page, largest_memory - u64::from(HEADER_BYTES))
}

fn memory_bytes(size: RingSize) -> Result<jint, RingMemoryTooLarge> {
    jint::try_from(u64::from(HEADER_BYTES).saturating_add(size.bytes())).map_err(RingMemoryTooLarge)
}

#[derive(Debug)]
pub struct RingMemoryTooLarge(TryFromIntError);

impl Display for RingMemoryTooLarge {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("the shared memory of a ring does not fit a Java int")
    }
}

impl StdError for RingMemoryTooLarge {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        Some(&self.0)
    }
}
