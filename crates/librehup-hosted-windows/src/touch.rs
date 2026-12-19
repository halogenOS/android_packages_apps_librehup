// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowTouch {
    pub finger: Finger,
    pub phase: TouchPhase,
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Finger(u8);

impl Finger {
    pub const FIRST: Self = Self(0);

    #[must_use]
    pub const fn new(slot: u8) -> Self {
        Self(slot)
    }

    #[must_use]
    pub const fn slot(self) -> u8 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TouchPhase {
    Down,
    Move,
    Up,
    Cancel,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TimedTouch {
    pub touch: WindowTouch,
    pub down_at: Duration,
    pub at: Duration,
}

impl TimedTouch {
    pub(crate) fn next(earlier: Option<Self>, touch: WindowTouch, at: Duration) -> Option<Self> {
        let down_at = match (touch.phase, earlier) {
            (TouchPhase::Down, _) => at,
            (_, Some(earlier)) => earlier.down_at,
            (_, None) => return None,
        };
        Some(Self { touch, down_at, at })
    }

    pub(crate) const fn is_down(self) -> bool {
        matches!(self.touch.phase, TouchPhase::Down | TouchPhase::Move)
    }

    pub(crate) fn cancelled(self) -> Self {
        Self {
            touch: WindowTouch {
                phase: TouchPhase::Cancel,
                ..self.touch
            },
            ..self
        }
    }
}
