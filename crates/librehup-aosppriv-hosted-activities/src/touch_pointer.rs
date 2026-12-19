// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_hosted_windows::Finger;

#[cfg(test)]
mod tests;

const VIRTUAL_TOUCHSCREEN_POINTERS: u8 = 16;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TouchPointer(u8);

impl TouchPointer {
    #[must_use]
    pub const fn of(finger: Finger) -> Option<Self> {
        if finger.slot() < VIRTUAL_TOUCHSCREEN_POINTERS {
            Some(Self(finger.slot()))
        } else {
            None
        }
    }

    #[must_use]
    pub fn id(self) -> i32 {
        i32::from(self.0)
    }
}
