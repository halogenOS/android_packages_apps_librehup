// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::num::NonZeroU32;

use crate::device_status::{
    BatteryLevel, BatteryPower, BatteryReading, DeviceStatus, MobileNetwork, SignalBars,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DeviceStatusChange {
    Signal(SignalBars),
    MobileNetwork(Option<MobileNetwork>),
    Battery(Option<BatteryReading>),
}

impl DeviceStatusChange {
    #[must_use]
    pub fn battery(level: i32, scale: i32, plugged_in: bool) -> Self {
        let level = u32::try_from(level).ok();
        let scale = u32::try_from(scale).ok().and_then(NonZeroU32::new);
        let power = if plugged_in {
            BatteryPower::PluggedIn
        } else {
            BatteryPower::OnBattery
        };
        let reading = (level.zip(scale))
            .and_then(|(level, scale)| BatteryLevel::new(level, scale))
            .map(|level| BatteryReading { level, power });
        Self::Battery(reading)
    }

    #[must_use]
    pub const fn applied_to(self, status: DeviceStatus) -> DeviceStatus {
        match self {
            Self::Signal(bars) => DeviceStatus {
                signal: Some(bars),
                ..status
            },
            Self::MobileNetwork(mobile_network) => DeviceStatus {
                mobile_network,
                ..status
            },
            Self::Battery(battery) => DeviceStatus { battery, ..status },
        }
    }
}
