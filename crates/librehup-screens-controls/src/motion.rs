// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use lavashell_core::prelude::{
    BoundsMotion, Dp, Easing, FinitePoint, Presence, Spring, Transition, Tween, cubic_bezier,
    spring,
};

pub const GEOMETRY: Spring = spring!(Duration::from_millis(400), 0.9);

pub const BAR_DOCK: Tween = Tween {
    duration: Duration::from_millis(360),
    delay: Duration::ZERO,
    easing: cubic_bezier!(0.22, 1.0, 0.36, 1.0),
    preserve_velocity: false,
};

pub const PRESENCE: Spring = spring!(Duration::from_millis(300), 1.0);

pub const PAGE_SLIDE: Spring = spring!(Duration::from_millis(400), 0.77);

pub const CROSSFADE: Tween = Tween {
    duration: Duration::from_millis(200),
    delay: Duration::ZERO,
    easing: Easing::QuartOut,
    preserve_velocity: false,
};

pub const PIECE_SLIDE: Dp = Dp::new(8.0);

#[must_use]
pub fn moving_piece(away: FinitePoint) -> Transition {
    let gone = gone_by(away);
    Transition::new(GEOMETRY)
        .enter(gone)
        .exit_with(gone, PRESENCE)
}

#[must_use]
pub fn fading_piece(away: FinitePoint) -> Transition {
    let gone = gone_by(away);
    Transition {
        bounds: BoundsMotion::Instant,
        ..Transition::new(PRESENCE).enter(gone).exit(gone)
    }
}

#[must_use]
pub fn crossfading() -> Transition {
    Transition {
        bounds: BoundsMotion::Instant,
        ..Transition::new(CROSSFADE)
            .enter(Presence::fade())
            .exit(Presence::fade())
    }
}

#[must_use]
pub fn gone_by(away: FinitePoint) -> Presence {
    Presence::fade().slide(away)
}
