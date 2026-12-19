// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::num::NonZeroU32;

use librehup_settings_core::{
    BatteryLevel, BatteryPower, BatteryReading, DeviceStatus, DeviceStatusChange, MobileNetwork,
    SignalBars,
};

const HUNDRED: NonZeroU32 = NonZeroU32::MIN.saturating_add(99);

fn reading(percent: u32, power: BatteryPower) -> Option<BatteryReading> {
    BatteryLevel::new(percent, HUNDRED).map(|level| BatteryReading { level, power })
}

#[test]
fn a_level_within_its_scale_is_the_battery_with_its_power() {
    for (plugged_in, power) in [
        (false, BatteryPower::OnBattery),
        (true, BatteryPower::PluggedIn),
    ] {
        for (level, percent) in [(0, 0), (42, 42), (100, 100)] {
            let expected = reading(percent, power);
            assert!(expected.is_some());
            assert_eq!(
                DeviceStatusChange::battery(level, 100, plugged_in),
                DeviceStatusChange::Battery(expected)
            );
        }
    }
}

#[test]
fn a_level_outside_a_positive_scale_leaves_the_battery_unknown() {
    for (level, scale) in [
        (-1, 100),
        (101, 100),
        (0, 0),
        (5, -100),
        (i32::MIN, i32::MIN),
    ] {
        assert_eq!(
            DeviceStatusChange::battery(level, scale, true),
            DeviceStatusChange::Battery(None),
            "{level} of {scale}"
        );
    }
}

#[test]
fn a_change_replaces_only_its_own_part_of_the_status() {
    let charging = reading(80, BatteryPower::PluggedIn);
    let status = DeviceStatus {
        signal: Some(SignalBars::Poor),
        mobile_network: Some(MobileNetwork::FourG),
        battery: charging,
    };

    let signal = DeviceStatusChange::Signal(SignalBars::Great).applied_to(status);
    let network = DeviceStatusChange::MobileNetwork(Some(MobileNetwork::FiveG)).applied_to(status);
    let cleared_network = DeviceStatusChange::MobileNetwork(None).applied_to(status);
    let battery = DeviceStatusChange::Battery(None).applied_to(status);

    assert_eq!(
        signal,
        DeviceStatus {
            signal: Some(SignalBars::Great),
            mobile_network: Some(MobileNetwork::FourG),
            battery: charging,
        }
    );
    assert_eq!(
        network,
        DeviceStatus {
            signal: Some(SignalBars::Poor),
            mobile_network: Some(MobileNetwork::FiveG),
            battery: charging,
        }
    );
    assert_eq!(
        cleared_network,
        DeviceStatus {
            signal: Some(SignalBars::Poor),
            mobile_network: None,
            battery: charging,
        }
    );
    assert_eq!(
        battery,
        DeviceStatus {
            signal: Some(SignalBars::Poor),
            mobile_network: Some(MobileNetwork::FourG),
            battery: None,
        }
    );
}

#[test]
fn battery_percent_rounds_nearest_across_scales() {
    let cases = [
        (0, 100, 0),
        (83, 100, 83),
        (100, 100, 100),
        (1, 3, 33),
        (2, 3, 67),
        (1, 2, 50),
        (1, 200, 1),
        (0, 1, 0),
        (1, 1, 100),
        (u32::MAX, u32::MAX, 100),
    ];
    for (level, scale, expected) in cases {
        let scale = NonZeroU32::new(scale);
        let battery = scale.and_then(|scale| BatteryLevel::new(level, scale));
        assert_eq!(
            battery.map(BatteryLevel::percent),
            Some(expected),
            "{level}/{scale:?}"
        );
    }
}

#[test]
fn battery_is_low_only_on_battery_at_or_below_threshold() {
    for (percent, power, expected) in [
        (0, BatteryPower::OnBattery, true),
        (14, BatteryPower::OnBattery, true),
        (15, BatteryPower::OnBattery, true),
        (16, BatteryPower::OnBattery, false),
        (100, BatteryPower::OnBattery, false),
        (0, BatteryPower::PluggedIn, false),
        (15, BatteryPower::PluggedIn, false),
        (83, BatteryPower::PluggedIn, false),
    ] {
        let battery = reading(percent, power);
        assert_eq!(
            battery.map(BatteryReading::is_low),
            Some(expected),
            "{percent}% {power:?}"
        );
    }
}

#[test]
fn each_mobile_network_has_its_short_label() {
    let labels = [
        (MobileNetwork::FiveGPlus, "5G+"),
        (MobileNetwork::FiveG, "5G"),
        (MobileNetwork::FourG, "4G"),
        (MobileNetwork::ThreeG, "3G"),
        (MobileNetwork::HPlus, "H+"),
        (MobileNetwork::Edge, "E"),
        (MobileNetwork::Gprs, "G"),
    ];
    for (network, expected) in labels {
        assert_eq!(network.label(), expected);
    }
}
