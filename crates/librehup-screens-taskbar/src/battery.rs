// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_enum_values::enum_with_values;
use librehup_settings_core::BatteryLevel;

enum_with_values! {
    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    pub(crate) enum BatteryCharge {
        Empty,
        Low,
        Medium,
        Full,
    }

    const ALL;
}

impl BatteryCharge {
    const fn bars(self) -> f64 {
        match self {
            Self::Empty => 0.0,
            Self::Low => 1.0,
            Self::Medium => 2.0,
            Self::Full => 3.0,
        }
    }

    pub(crate) fn nearest(level: BatteryLevel) -> Self {
        let bars = level.share() * Self::Full.bars();
        let distance = |charge: Self| (charge.bars() - bars).abs();
        Self::ALL.into_iter().fold(Self::Empty, |nearest, charge| {
            if distance(charge) < distance(nearest) {
                charge
            } else {
                nearest
            }
        })
    }
}
