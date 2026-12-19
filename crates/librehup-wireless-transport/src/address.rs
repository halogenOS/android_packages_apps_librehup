// SPDX-License-Identifier: GPL-3.0-only
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ServiceUuid([u8; 16]);

impl ServiceUuid {
    pub const AAP_BOOTSTRAP: Self = Self([
        0x4d, 0xe1, 0x7a, 0x00, 0x52, 0xcb, 0x11, 0xe6, 0xbd, 0xf4, 0x08, 0x00, 0x20, 0x0c, 0x9a,
        0x66,
    ]);

    #[must_use]
    pub fn most_significant_bits(self) -> u64 {
        u64::from_be_bytes([
            self.0[0], self.0[1], self.0[2], self.0[3], self.0[4], self.0[5], self.0[6], self.0[7],
        ])
    }

    #[must_use]
    pub fn least_significant_bits(self) -> u64 {
        u64::from_be_bytes([
            self.0[8], self.0[9], self.0[10], self.0[11], self.0[12], self.0[13], self.0[14],
            self.0[15],
        ])
    }
}
