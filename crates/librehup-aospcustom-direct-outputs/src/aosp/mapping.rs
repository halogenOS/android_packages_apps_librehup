// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::io;
use std::os::fd::AsRawFd;
use std::ptr::{self, NonNull};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use librehup_aosp_host::log_warning;
use librehup_hosted_audio::OutsideRing;
use ndk::shared_memory::SharedMemory;

use crate::aosp::OpenError;
use crate::header::{HEADER_BYTES, WideField, WordField};
use crate::memory::OutputMemory;

pub struct Mapping {
    address: NonNull<u8>,
    length: usize,
    mapped_bytes: u64,
}

// SAFETY: The mapping belongs to this value alone and is unmapped only by its drop. Every access
// through it is an atomic header field or a copy of frames, neither of which depends on the
// thread, so moving the value to another thread is sound.
unsafe impl Send for Mapping {}

impl Mapping {
    pub(crate) fn map(memory: &SharedMemory) -> Result<Self, OpenError> {
        let length = memory.size();
        let mapped_bytes = u64::try_from(length).map_err(OpenError::Size)?;
        if mapped_bytes < HEADER_BYTES {
            return Err(OpenError::NoHeader(mapped_bytes));
        }
        // SAFETY: mmap with a null address picks a fresh range of `length` bytes, the size of the
        // shared memory, and changes no memory of the process. Its result is checked below before
        // it is used. A safe mapping API is not among the dependencies.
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
            return Err(OpenError::Map(io::Error::last_os_error()));
        }
        let address = NonNull::new(address.cast()).ok_or(OpenError::NullMapping)?;
        Ok(Self {
            address,
            length,
            mapped_bytes,
        })
    }

    fn field<T>(&self, offset: usize) -> *mut T {
        self.address.as_ptr().wrapping_add(offset).cast()
    }
}

impl OutputMemory for Mapping {
    fn mapped_bytes(&self) -> u64 {
        self.mapped_bytes
    }

    fn word(&self, field: WordField) -> u32 {
        // SAFETY: Every word offset lies inside the 128-byte header and is 4-byte aligned, map
        // checked that the mapping holds the header, and the mapping is page aligned and lives as
        // long as `self`. The writer accesses the words only as atomics of the same width or
        // stored them before it handed out the memory.
        unsafe { AtomicU32::from_ptr(self.field(field.offset())) }.load(Ordering::Acquire)
    }

    fn wide(&self, field: WideField) -> u64 {
        // SAFETY: Every 64-bit field offset lies inside the 128-byte header and is 8-byte
        // aligned, map checked that the mapping holds the header, and the mapping is page aligned
        // and lives as long as `self`. The writer accesses the fields only as lock-free atomics of
        // the same width.
        unsafe { AtomicU64::from_ptr(self.field(field.offset())) }.load(Ordering::Acquire)
    }

    fn publish_read_position(&self, frames: u64) {
        let read = WideField::ReadPosition.offset();
        let futex = self.field::<u32>(WordField::WriterFutex.offset());
        // SAFETY: As in wide and word: the offsets lie inside the header of the live mapping,
        // aligned for their width, and the writer accesses both only as atomics.
        let (read, wakeups) = unsafe {
            (
                AtomicU64::from_ptr(self.field(read)),
                AtomicU32::from_ptr(futex),
            )
        };
        read.store(frames, Ordering::Release);
        let _wakeups_before = wakeups.fetch_add(1, Ordering::Release);
        // SAFETY: FUTEX_WAKE only reads the address, which lies in the live shared mapping, and
        // wakes the writer waiting on it. The flag is not private, since the writer is another
        // process. No safe futex call is among the dependencies.
        let woken = unsafe { libc::syscall(libc::SYS_futex, futex, libc::FUTEX_WAKE, i32::MAX) };
        if woken < 0 {
            log_warning(
                "cannot wake the app writing a direct output",
                &io::Error::last_os_error(),
            );
        }
    }

    fn copy(&self, offset: u64, count: u64, into: &mut Vec<u8>) -> Result<(), OutsideRing> {
        let count = usize::try_from(count).map_err(|_| OutsideRing)?;
        let start = usize::try_from(offset)
            .ok()
            .filter(|start| {
                start
                    .checked_add(count)
                    .is_some_and(|end| end <= self.length)
            })
            .map(|start| self.field::<u8>(start))
            .ok_or(OutsideRing)?;
        into.extend((0..count).map(|index| {
            // SAFETY: The check above keeps the bytes inside the mapping. The read is volatile
            // because the app writes the shared frames; the ring reloads the discard position
            // after the copy and silences frames the writer reused meanwhile.
            unsafe { start.add(index).read_volatile() }
        }));
        Ok(())
    }
}

impl Drop for Mapping {
    fn drop(&mut self) {
        // SAFETY: The mapping was made by mmap at this address with this length and belongs to
        // this value alone, which drop gives up, so no reference into it outlives this call.
        let unmapped = unsafe { libc::munmap(self.address.as_ptr().cast(), self.length) };
        if unmapped != 0 {
            log_warning(
                "cannot unmap the shared memory of a direct output",
                &io::Error::last_os_error(),
            );
        }
    }
}
