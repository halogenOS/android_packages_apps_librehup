// SPDX-License-Identifier: GPL-3.0-only
use std::array;

const GOLDEN_GAMMA: u64 = 0x9E37_79B9_7F4A_7C15;

const UNIFORM_RANGE: f64 = 4_294_967_296.0;

#[derive(Debug, Default)]
pub(crate) struct Dither {
    state: u64,
}

impl Dither {
    pub(crate) fn next(&mut self) -> f64 {
        let bytes = self.next_bits().to_le_bytes();
        let half = |at: usize| u32::from_le_bytes(array::from_fn(|index| bytes[at + index]));
        uniform(half(0)) + uniform(half(4)) - 1.0
    }

    fn next_bits(&mut self) -> u64 {
        self.state = self.state.wrapping_add(GOLDEN_GAMMA);
        let mixed = (self.state ^ (self.state >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        mixed ^ (mixed >> 31)
    }
}

fn uniform(bits: u32) -> f64 {
    f64::from(bits) / UNIFORM_RANGE
}
