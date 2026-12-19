// SPDX-License-Identifier: GPL-3.0-only
use librehup_media_core::TransportAction;
use librehup_screens_controls::{AppBadge, accessible_app_name};
use librehup_settings_core::{BatteryPower, BatteryReading, MobileNetwork, SignalBars};

use crate::LauncherButton;

pub(crate) const BACK: &str = "Back";
pub(crate) const REMOVE_FROM_HOME: &str = "Remove from home";

pub(crate) fn battery_label(reading: BatteryReading) -> String {
    let percent = reading.level.percent();
    match reading.power {
        BatteryPower::OnBattery => format!("Battery {percent}%"),
        BatteryPower::PluggedIn => format!("Battery {percent}%, charging"),
    }
}

pub(crate) fn signal_label(signal: SignalBars, network: Option<MobileNetwork>) -> String {
    let bars = signal.bars();
    match network {
        Some(network) => format!(
            "{}, mobile signal, {bars} of {} bars",
            network_name(network),
            SignalBars::MOST
        ),
        None => format!("Mobile signal, {bars} of {} bars", SignalBars::MOST),
    }
}

const fn network_name(network: MobileNetwork) -> &'static str {
    match network {
        MobileNetwork::FiveGPlus => "5G+",
        MobileNetwork::FiveG => "5G",
        MobileNetwork::FourG => "4G",
        MobileNetwork::ThreeG => "3G",
        MobileNetwork::HPlus => "HSPA+",
        MobileNetwork::Edge => "EDGE",
        MobileNetwork::Gprs => "GPRS",
    }
}

pub(crate) fn home_slot_label(name: &str, badge: Option<AppBadge>) -> String {
    accessible_app_name(name, badge)
}

pub(crate) fn open_media_app_label(app_name: &str) -> String {
    format!("Open {app_name}")
}

pub(crate) const fn launcher_label(button: LauncherButton) -> &'static str {
    match button {
        LauncherButton::ShowLauncher => "All apps",
        LauncherButton::HideLauncher => "Close all apps",
        LauncherButton::ShowHome => "Home",
    }
}

pub(crate) const fn transport_label(action: TransportAction) -> &'static str {
    match action {
        TransportAction::Play => "Play",
        TransportAction::Pause => "Pause",
        TransportAction::Previous => "Previous track",
        TransportAction::Next => "Next track",
    }
}
