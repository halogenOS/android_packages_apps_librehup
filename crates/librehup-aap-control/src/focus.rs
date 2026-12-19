// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use librehup_aap_registry::ServiceEvent;

const SHORTEST_RETRY_MS: u64 = 1_000;
const LONGEST_RETRY_MS: u64 = 8_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AudioFocus {
    Gain,
    GainTransient,
    Loss,
    LossTransientCanDuck,
    LossTransient,
    GainMediaOnly,
    GainTransientGuidanceOnly,
}

impl ServiceEvent for AudioFocus {}

impl AudioFocus {
    pub(crate) fn from_wire(mode: i32) -> Option<Self> {
        match mode {
            1 => Some(Self::Gain),
            2 => Some(Self::GainTransient),
            3 => Some(Self::Loss),
            4 => Some(Self::LossTransientCanDuck),
            5 => Some(Self::LossTransient),
            6 => Some(Self::GainMediaOnly),
            7 => Some(Self::GainTransientGuidanceOnly),
            _ => None,
        }
    }

    #[must_use]
    pub const fn allows(self, role: SoundRole) -> bool {
        match self {
            Self::Gain | Self::GainTransient | Self::LossTransientCanDuck => true,
            Self::GainMediaOnly => matches!(role, SoundRole::Media),
            Self::GainTransientGuidanceOnly => matches!(role, SoundRole::Guidance),
            Self::Loss | Self::LossTransient => false,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SoundRole {
    Media,
    Guidance,
    System,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NavigationFocus {
    Native,
    Projected,
    Unknown(i32),
}

impl ServiceEvent for NavigationFocus {}

impl NavigationFocus {
    pub(crate) fn from_wire(mode: i32) -> Self {
        match mode {
            1 => Self::Native,
            2 => Self::Projected,
            unknown => Self::Unknown(unknown),
        }
    }

    pub(crate) const fn wire_value(self) -> i32 {
        match self {
            Self::Native => 1,
            Self::Projected => 2,
            Self::Unknown(mode) => mode,
        }
    }
}

pub(crate) fn retry_delay(attempt: u32, random: u64) -> Duration {
    let exponent = attempt.saturating_sub(1).min(3);
    let base_ms = (SHORTEST_RETRY_MS << exponent).min(LONGEST_RETRY_MS);
    let delay_ms = base_ms / 2 + random % (base_ms / 2 + 1);
    Duration::from_millis(delay_ms)
}
