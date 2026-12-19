// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_hosted_audio::OutsideRing;

use crate::header::{WideField, WordField};

pub trait OutputMemory {
    fn mapped_bytes(&self) -> u64;

    fn word(&self, field: WordField) -> u32;

    fn wide(&self, field: WideField) -> u64;

    fn publish_read_position(&self, frames: u64);

    /// # Errors
    /// Returns an error when the bytes pass the end of the memory.
    fn copy(&self, offset: u64, count: u64, into: &mut Vec<u8>) -> Result<(), OutsideRing>;
}
