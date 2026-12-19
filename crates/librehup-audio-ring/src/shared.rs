// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::num::NonZeroU64;
use std::sync::atomic::Ordering;

use crate::Field;

pub(crate) mod sealed {
    use std::sync::atomic::AtomicI64;

    use crate::Field;

    pub trait HeaderFields {
        fn field(&self, field: Field) -> &AtomicI64;
    }
}

pub trait SharedRing: sealed::HeaderFields {
    fn ring_bytes(&self) -> NonZeroU64;

    /// # Errors
    /// Returns an error when the bytes pass the end of the ring.
    fn copy_into_ring(&self, offset: u64, bytes: &[u8]) -> Result<(), OutsideRing>;

    /// # Errors
    /// Returns an error when the bytes pass the end of the ring.
    fn copy_from_ring(
        &self,
        offset: u64,
        count: u64,
        into: &mut Vec<u8>,
    ) -> Result<(), OutsideRing>;

    fn load(&self, field: Field) -> i64 {
        self.field(field).load(Ordering::Acquire)
    }

    fn store(&self, field: Field, value: i64) {
        self.field(field).store(value, Ordering::Release);
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct OutsideRing;

impl Display for OutsideRing {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("the bytes lie outside the ring")
    }
}

impl StdError for OutsideRing {}
