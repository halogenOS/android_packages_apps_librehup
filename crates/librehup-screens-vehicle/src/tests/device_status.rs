// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::num::NonZeroU32;

use librehup_screens_taskbar::Part as TaskbarPart;
use librehup_settings_core::{
    BatteryLevel, BatteryPower, BatteryReading, DeviceStatus, SignalBars,
};

use super::{TestError, TestResult, Vehicle};

const PERCENT: NonZeroU32 = NonZeroU32::MIN.saturating_add(99);

fn status(bars: SignalBars, percent: u32, power: BatteryPower) -> DeviceStatus {
    DeviceStatus {
        signal: Some(bars),
        mobile_network: None,
        battery: BatteryLevel::new(percent, PERCENT).map(|level| BatteryReading { level, power }),
    }
}

fn names(vehicle: &Vehicle) -> Result<(Option<String>, Option<String>), TestError> {
    Ok((
        vehicle.accessible_name(&TaskbarPart::Signal.tag())?,
        vehicle.accessible_name(&TaskbarPart::Battery.tag())?,
    ))
}

#[test]
fn the_taskbar_shows_signal_and_battery_only_once_the_device_reports_them() -> TestResult {
    let mut vehicle = Vehicle::at_home()?;
    assert!(!vehicle.composes(&TaskbarPart::Signal.tag()));
    assert!(!vehicle.composes(&TaskbarPart::Battery.tag()));

    vehicle
        .screen
        .set_device_status(status(SignalBars::Good, 80, BatteryPower::OnBattery));
    vehicle.settle()?;

    assert!(vehicle.composes(&TaskbarPart::Signal.tag()));
    assert!(vehicle.composes(&TaskbarPart::Battery.tag()));
    vehicle.screen.set_device_status(DeviceStatus::default());
    vehicle.settle()?;
    assert!(!vehicle.composes(&TaskbarPart::Signal.tag()));
    assert!(!vehicle.composes(&TaskbarPart::Battery.tag()));
    Ok(())
}

#[test]
fn a_new_reading_from_the_device_replaces_the_shown_one() -> TestResult {
    let mut vehicle = Vehicle::at_home()?;
    vehicle
        .screen
        .set_device_status(status(SignalBars::Good, 80, BatteryPower::OnBattery));
    vehicle.settle()?;
    let (signal, battery) = names(&vehicle)?;

    vehicle
        .screen
        .set_device_status(status(SignalBars::Poor, 80, BatteryPower::PluggedIn));
    vehicle.settle()?;

    let (later_signal, later_battery) = names(&vehicle)?;
    assert!(signal.is_some() && battery.is_some());
    assert_ne!(later_signal, signal);
    assert_ne!(later_battery, battery);
    Ok(())
}
