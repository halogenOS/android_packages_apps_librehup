// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::io;
use std::mem::ManuallyDrop;
use std::num::NonZeroU64;
use std::os::fd::AsRawFd;
use std::ptr::{self, NonNull};
use std::sync::atomic::AtomicI64;

use jni::Env;
use jni::objects::JObject;
use ndk::shared_memory::SharedMemory;

use crate::aosp::HEADER_LENGTH;
use crate::shared::sealed::HeaderFields;
use crate::{Field, OutsideRing, SharedRing};

pub struct RingMapping {
    mapping: NonNull<u8>,
    length: usize,
    ring_bytes: NonZeroU64,
}

// SAFETY: The mapping belongs to this value alone and is unmapped only by its unmap or drop. Every access
// through it is an atomic header field or a copy of ring bytes, neither of which depends on the
// thread, so moving the value to another thread is sound.
unsafe impl Send for RingMapping {}

impl RingMapping {
    /// # Errors
    /// Returns an error when the memory cannot be duplicated or mapped, or has zero bytes after the
    /// header for a ring.
    pub fn map(env: &Env<'_>, memory: &JObject<'_>) -> Result<Self, RingMapError> {
        let memory = SharedMemory::dup_from_java(env.get_raw().cast(), memory.as_raw().cast())
            .map_err(RingMapError::Duplicate)?;
        let length = memory.size();
        let ring_bytes = length
            .checked_sub(HEADER_LENGTH)
            .and_then(|bytes| NonZeroU64::new(u64::try_from(bytes).ok()?))
            .ok_or(RingMapError::NoRing(length))?;
        // SAFETY: mmap with a null address picks a fresh range of `length` bytes, the size of the
        // open descriptor, and changes no memory of the process. Its result is checked below
        // before it is used. A safe mapping API is not among the dependencies.
        let address = unsafe {
            libc::mmap(
                ptr::null_mut(),
                length,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                memory.as_raw_fd(),
                0,
            )
        };
        if address == libc::MAP_FAILED {
            return Err(RingMapError::Map(io::Error::last_os_error()));
        }
        let mapping = NonNull::new(address.cast()).ok_or(RingMapError::NullMapping)?;
        Ok(Self {
            mapping,
            length,
            ring_bytes,
        })
    }

    /// # Errors
    /// Returns the error of munmap.
    pub fn unmap(self) -> Result<(), io::Error> {
        ManuallyDrop::new(self).release()
    }

    fn release(&self) -> Result<(), io::Error> {
        // SAFETY: The mapping was made by mmap at this address with this length and belongs to this
        // value alone. Both callers, unmap and drop, give up the value, so no reference into the
        // mapping outlives this call and it is unmapped once.
        let unmapped = unsafe { libc::munmap(self.mapping.as_ptr().cast(), self.length) };
        if unmapped == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }

    fn ring_part(&self, offset: u64, count: usize) -> Result<*mut u8, OutsideRing> {
        let offset = u64::try_from(count)
            .ok()
            .and_then(|count| offset.checked_add(count))
            .filter(|end| *end <= self.ring_bytes.get())
            .and_then(|_| usize::try_from(offset).ok())
            .ok_or(OutsideRing)?;
        Ok(self.mapping.as_ptr().wrapping_add(HEADER_LENGTH + offset))
    }
}

impl HeaderFields for RingMapping {
    fn field(&self, field: Field) -> &AtomicI64 {
        // SAFETY: Every field offset lies inside the header and is 64-bit aligned, which the
        // build checks, and map checked that the mapping contains the header, so the pointer lies
        // in the mapping, which is page aligned and lives as long as `self`. The other side reads
        // and writes the header fields only with atomic accesses of the same width, as the
        // contract asks.
        unsafe { AtomicI64::from_ptr(self.mapping.as_ptr().add(field.offset()).cast()) }
    }
}

impl SharedRing for RingMapping {
    fn ring_bytes(&self) -> NonZeroU64 {
        self.ring_bytes
    }

    fn copy_into_ring(&self, offset: u64, bytes: &[u8]) -> Result<(), OutsideRing> {
        let start = self.ring_part(offset, bytes.len())?;
        // SAFETY: ring_part checked that the bytes lie inside the ring of the mapping, which a
        // slice of this process cannot overlap. The other side does not read them before the
        // write position that the app stores after this copy with release ordering.
        unsafe { ptr::copy_nonoverlapping(bytes.as_ptr(), start, bytes.len()) };
        Ok(())
    }

    fn copy_from_ring(
        &self,
        offset: u64,
        count: u64,
        into: &mut Vec<u8>,
    ) -> Result<(), OutsideRing> {
        let count = usize::try_from(count).map_err(|_| OutsideRing)?;
        let start = self.ring_part(offset, count)?;
        into.extend((0..count).map(|index| {
            // SAFETY: ring_part checked that the bytes lie inside the ring of the mapping.
            // The read is volatile because the memory is shared with the app, which writes the
            // bytes before the write position that librehup read with acquire ordering and does
            // not write them again before librehup publishes a read position past them.
            unsafe { start.add(index).read_volatile() }
        }));
        Ok(())
    }
}

impl Drop for RingMapping {
    fn drop(&mut self) {
        if let Err(error) = self.release() {
            log::warn!("cannot unmap the shared memory of a ring: {error}");
        }
    }
}

#[derive(Debug)]
pub enum RingMapError {
    Duplicate(io::Error),
    NoRing(usize),
    Map(io::Error),
    NullMapping,
}

impl Display for RingMapError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Duplicate(_) => {
                formatter.write_str("cannot duplicate the shared memory of a ring")
            }
            Self::NoRing(bytes) => write!(
                formatter,
                "a shared memory of {bytes} bytes has zero bytes of ring after the header"
            ),
            Self::Map(_) => formatter.write_str("cannot map the shared memory of a ring"),
            Self::NullMapping => {
                formatter.write_str("the shared memory of a ring was mapped at null")
            }
        }
    }
}

impl StdError for RingMapError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Duplicate(error) | Self::Map(error) => Some(error),
            Self::NoRing(_) | Self::NullMapping => None,
        }
    }
}
