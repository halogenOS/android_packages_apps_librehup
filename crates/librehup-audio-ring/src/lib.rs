// SPDX-License-Identifier: GPL-3.0-only
#![cfg_attr(not(target_os = "android"), forbid(unsafe_code))]

#[cfg(target_os = "android")]
mod aosp;
mod field;
mod played;
mod position;
mod shared;
#[cfg(any(test, feature = "test-support"))]
pub mod test_support;

#[cfg(target_os = "android")]
pub use aosp::{HEADER_BYTES, RingMapError, RingMapping};
pub use field::Field;
pub use played::{PlayedBlock, PlayedWriter};
pub use position::{Malformed, Position};
pub use shared::{OutsideRing, SharedRing};
