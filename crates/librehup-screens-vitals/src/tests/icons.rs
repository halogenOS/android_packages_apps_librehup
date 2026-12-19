// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use crate::icons::VitalsIcons;

#[test]
fn every_icon_of_the_vitals_app_decodes_from_lucide() {
    let decoded = VitalsIcons::new();
    assert!(decoded.is_ok(), "{:?}", decoded.err());
}
