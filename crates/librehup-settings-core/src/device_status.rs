// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::num::NonZeroU32;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct DeviceStatus {
    pub signal: Option<SignalBars>,
    pub mobile_network: Option<MobileNetwork>,
    pub battery: Option<BatteryReading>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MobileNetwork {
    FiveGPlus,
    FiveG,
    FourG,
    ThreeG,
    HPlus,
    Edge,
    Gprs,
}

impl MobileNetwork {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::FiveGPlus => "5G+",
            Self::FiveG => "5G",
            Self::FourG => "4G",
            Self::ThreeG => "3G",
            Self::HPlus => "H+",
            Self::Edge => "E",
            Self::Gprs => "G",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SignalBars {
    NoneOrUnknown,
    Poor,
    Moderate,
    Good,
    Great,
}

impl SignalBars {
    pub const MOST: u8 = Self::Great.bars();

    #[must_use]
    pub const fn bars(self) -> u8 {
        match self {
            Self::NoneOrUnknown => 0,
            Self::Poor => 1,
            Self::Moderate => 2,
            Self::Good => 3,
            Self::Great => 4,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BatteryReading {
    pub level: BatteryLevel,
    pub power: BatteryPower,
}

impl BatteryReading {
    pub const LOW_PERCENT: u8 = 15;

    #[must_use]
    pub fn is_low(self) -> bool {
        matches!(self.power, BatteryPower::OnBattery) && self.level.percent() <= Self::LOW_PERCENT
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BatteryPower {
    OnBattery,
    PluggedIn,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BatteryLevel {
    level: u32,
    scale: NonZeroU32,
}

impl BatteryLevel {
    #[must_use]
    pub const fn new(level: u32, scale: NonZeroU32) -> Option<Self> {
        if level > scale.get() {
            return None;
        }
        Some(Self { level, scale })
    }

    #[must_use]
    pub fn share(self) -> f64 {
        f64::from(self.level) / f64::from(self.scale.get())
    }

    #[must_use]
    pub fn percent(self) -> u8 {
        let level = u64::from(self.level);
        let scale = u64::from(self.scale.get());
        let rounded = (level * 100 + scale / 2) / scale;
        u8::try_from(rounded).unwrap_or(100)
    }
}
