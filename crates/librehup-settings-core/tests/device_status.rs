// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::num::NonZeroU32;

use librehup_settings_core::BatteryLevel;

const HUNDRED: NonZeroU32 = NonZeroU32::MIN.saturating_add(99);
const FOUR: NonZeroU32 = NonZeroU32::MIN.saturating_add(3);

#[test]
fn a_battery_level_is_its_share_of_the_scale_of_the_device() {
    let shares = [(0, HUNDRED, 0.0), (42, HUNDRED, 0.42), (3, FOUR, 0.75)];
    for (level, scale, share) in shares {
        let read = BatteryLevel::new(level, scale).map(BatteryLevel::share);
        assert_eq!(read, Some(share), "{level} of {scale}");
    }
}

#[test]
fn a_battery_level_reaches_the_scale_and_no_further() {
    assert_eq!(
        BatteryLevel::new(100, HUNDRED).map(BatteryLevel::share),
        Some(1.0)
    );
    assert_eq!(BatteryLevel::new(101, HUNDRED), None);
    assert_eq!(BatteryLevel::new(5, FOUR), None);
}
