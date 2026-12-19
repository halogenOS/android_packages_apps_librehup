// SPDX-License-Identifier: GPL-3.0-only
use std::mem;
use std::num::{NonZeroU32, NonZeroU64};

use crate::PcmFormat;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PageSize(NonZeroU64);

impl PageSize {
    #[must_use]
    pub const fn new(bytes: NonZeroU64) -> Self {
        Self(bytes)
    }

    fn round_up(self, bytes: u64) -> RingSize {
        RingSize(bytes.div_ceil(self.0.get()).saturating_mul(self.0.get()))
    }

    const fn round_down(self, bytes: u64) -> u64 {
        bytes / self.0.get() * self.0.get()
    }

    pub(crate) fn start_size(self, credit: NonZeroU32, format: PcmFormat) -> RingSize {
        self.round_up(u64::from(credit.get()).saturating_mul(format.packet_bytes()))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RingMemory {
    page: PageSize,
    largest: RingSize,
}

impl RingMemory {
    #[must_use]
    pub const fn new(page: PageSize, largest_ring_bytes: u64) -> Self {
        Self {
            page,
            largest: RingSize(page.round_down(largest_ring_bytes)),
        }
    }

    pub(crate) fn ring_holding(self, bytes: u64) -> Option<RingSize> {
        let size = self.page.round_up(bytes);
        (size <= self.largest).then_some(size)
    }

    pub(crate) fn start_size(self, credit: NonZeroU32, format: PcmFormat) -> RingSize {
        self.page.start_size(credit, format).min(self.largest)
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct RingSize(u64);

impl RingSize {
    #[must_use]
    pub const fn bytes(self) -> u64 {
        self.0
    }

    pub(crate) const fn of_capacity(capacity: NonZeroU64) -> Self {
        Self(capacity.get())
    }
}

#[derive(Debug)]
pub(crate) struct Sizer {
    memory: RingMemory,
    floor: RingSize,
    size: Option<RingSize>,
    longest_run: u64,
    run: u64,
    steady: u64,
    late: u64,
    least_queued: Option<u64>,
}

impl Sizer {
    pub(crate) const fn new(memory: RingMemory) -> Self {
        Self {
            memory,
            floor: RingSize(0),
            size: None,
            longest_run: 0,
            run: 0,
            steady: 0,
            late: 0,
            least_queued: None,
        }
    }

    pub(crate) fn start(&mut self, credit: NonZeroU32, format: PcmFormat) -> RingSize {
        self.floor = self.memory.start_size(credit, format);
        self.late = 0;
        self.resize(self.size.map_or(self.floor, |size| size.max(self.floor)))
    }

    pub(crate) fn late(&mut self, bytes: u64) {
        if self.late == 0 {
            self.longest_run = self.longest_run.max(mem::take(&mut self.run));
        }
        self.late = self.late.saturating_add(bytes);
    }

    pub(crate) fn on_time(&mut self, size: RingSize, frames: u64, queued: u64) -> Option<RingSize> {
        if self.late > 0 {
            let late = mem::take(&mut self.late).min(size.0);
            let larger = self
                .memory
                .page
                .round_up(size.0.saturating_add(late))
                .min(self.memory.largest);
            return (larger > size).then(|| self.resize(larger));
        }
        self.run = self.run.saturating_add(frames);
        self.steady = self.steady.saturating_add(frames);
        let least_queued = self.least_queued.map_or(queued, |least| least.min(queued));
        self.least_queued = Some(least_queued);
        if self.steady <= self.longest_run {
            return None;
        }
        let unused = self.memory.page.round_down(least_queued);
        let smaller = RingSize(size.0.saturating_sub(unused)).max(self.floor);
        (smaller < size).then(|| self.resize(smaller))
    }

    fn resize(&mut self, size: RingSize) -> RingSize {
        self.size = Some(size);
        self.steady = 0;
        self.least_queued = None;
        size
    }
}
