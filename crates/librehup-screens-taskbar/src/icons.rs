// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::Icon;
use lavashell_lucide as lucide;
use librehup_media_core::TransportAction;
use librehup_screens_controls::AppBadge;
use librehup_settings_core::{BatteryPower, BatteryReading, SignalBars};

use crate::LauncherButton;
use crate::battery::BatteryCharge;
use crate::part::Part;
use crate::slots::ShownSlotBadge;

#[derive(Clone, Copy)]
pub(crate) struct Icons {
    pub play: &'static Icon,
    pub pause: &'static Icon,
    pub previous: &'static Icon,
    pub next: &'static Icon,
    pub back: &'static Icon,
    pub music: &'static Icon,
    pub lock: &'static Icon,
    pub remove_from_home: &'static Icon,
    templated_app: &'static Icon,
    show_launcher: &'static Icon,
    hide_launcher: &'static Icon,
    show_home: &'static Icon,
    battery_empty: &'static Icon,
    battery_low: &'static Icon,
    battery_medium: &'static Icon,
    battery_full: &'static Icon,
    battery_plugged_in: &'static Icon,
    signal_none: &'static Icon,
    signal_poor: &'static Icon,
    signal_moderate: &'static Icon,
    signal_good: &'static Icon,
    signal_great: &'static Icon,
}

impl Icons {
    pub(crate) fn decode() -> Result<Self, lucide::Error> {
        Ok(Self {
            play: lucide::PLAY.icon()?,
            pause: lucide::PAUSE.icon()?,
            previous: lucide::SKIP_BACK.icon()?,
            next: lucide::SKIP_FORWARD.icon()?,
            back: lucide::ARROW_LEFT_TO_LINE.icon()?,
            music: lucide::EIGHTH_NOTES.icon()?,
            lock: lucide::LOCK_KEYHOLE.icon()?,
            remove_from_home: lucide::CIRCLE_MINUS.icon()?,
            templated_app: lucide::CAR_FRONT.icon()?,
            show_launcher: lucide::LAYOUT_GRID_CIRCLES.icon()?,
            hide_launcher: lucide::CIRCLE_CHEVRON_DOWN.icon()?,
            show_home: lucide::CIRCLE.icon()?,
            battery_empty: lucide::BATTERY.icon()?,
            battery_low: lucide::BATTERY_LOW.icon()?,
            battery_medium: lucide::BATTERY_MEDIUM.icon()?,
            battery_full: lucide::BATTERY_FULL.icon()?,
            battery_plugged_in: lucide::BATTERY_CHARGING.icon()?,
            signal_none: lucide::SIGNAL_ZERO.icon()?,
            signal_poor: lucide::SIGNAL_LOW.icon()?,
            signal_moderate: lucide::SIGNAL_MEDIUM.icon()?,
            signal_good: lucide::SIGNAL_HIGH.icon()?,
            signal_great: lucide::SIGNAL.icon()?,
        })
    }

    pub(crate) fn slot_badge(&self, badge: Option<AppBadge>, part: Part) -> Option<ShownSlotBadge> {
        badge.map(|badge| ShownSlotBadge {
            icon: match badge {
                AppBadge::TemplatedApp => self.templated_app,
            },
            part,
        })
    }

    pub(crate) const fn transport(&self, action: TransportAction) -> &'static Icon {
        match action {
            TransportAction::Play => self.play,
            TransportAction::Pause => self.pause,
            TransportAction::Previous => self.previous,
            TransportAction::Next => self.next,
        }
    }

    pub(crate) const fn launcher(&self, button: LauncherButton) -> &'static Icon {
        match button {
            LauncherButton::ShowLauncher => self.show_launcher,
            LauncherButton::HideLauncher => self.hide_launcher,
            LauncherButton::ShowHome => self.show_home,
        }
    }

    pub(crate) fn battery(&self, reading: BatteryReading) -> &'static Icon {
        match reading.power {
            BatteryPower::PluggedIn => self.battery_plugged_in,
            BatteryPower::OnBattery => match BatteryCharge::nearest(reading.level) {
                BatteryCharge::Empty => self.battery_empty,
                BatteryCharge::Low => self.battery_low,
                BatteryCharge::Medium => self.battery_medium,
                BatteryCharge::Full => self.battery_full,
            },
        }
    }

    pub(crate) const fn signal(&self, signal: SignalBars) -> &'static Icon {
        match signal {
            SignalBars::NoneOrUnknown => self.signal_none,
            SignalBars::Poor => self.signal_poor,
            SignalBars::Moderate => self.signal_moderate,
            SignalBars::Good => self.signal_good,
            SignalBars::Great => self.signal_great,
        }
    }
}
