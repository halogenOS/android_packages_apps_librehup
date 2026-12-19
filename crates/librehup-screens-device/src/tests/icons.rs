// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use crate::icons::Icons;

#[test]
fn every_icon_of_the_device_screen_decodes_from_lucide() {
    let decoded = Icons::decode();
    assert!(decoded.is_ok(), "{:?}", decoded.err());
}
