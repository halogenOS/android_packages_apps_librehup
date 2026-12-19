// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use lavashell_core::prelude::{
    BoundsMotion, Dp, FinitePoint, Point, Presence, Transition, Tween, constant,
};
use librehup_screens_controls::motion::{CROSSFADE, GEOMETRY, PRESENCE, gone_by};
use librehup_vehicle_apps::DriverSide;
use num_traits::ToPrimitive;

use crate::Launcher;
use crate::shell_app::ShellApp;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct AppMorph<'a>(pub &'a ShellApp);

impl AppMorph<'_> {
    #[must_use]
    pub fn transition() -> Transition {
        Transition::new(GEOMETRY)
            .scale()
            .exit_with(gone_by(FinitePoint::default()), PRESENCE)
    }

    #[must_use]
    pub fn content_reveal() -> Transition {
        Transition {
            bounds: BoundsMotion::Instant,
            ..Transition::new(CONTENT_REVEAL)
                .enter(Presence::fade())
                .bounds_only()
        }
    }
}

impl Launcher<'_> {
    pub(crate) fn morph_of<'b>(&self, app: &'b ShellApp) -> Option<&'b ShellApp> {
        (self.app_below != Some(app)).then_some(app)
    }
}

const CONTENT_REVEAL: Tween = Tween {
    duration: Duration::from_millis(160),
    delay: Duration::from_millis(240),
    ..CROSSFADE
};

const ROW_ENTRANCE: Tween = Tween {
    duration: Duration::from_millis(200),
    ..CROSSFADE
};
const ROW_ENTRANCE_SLIDE: SlideTowardDriver = SlideTowardDriver {
    left: constant!(FinitePoint::try_new(Point::new(Dp::new(-24.0), Dp::ZERO))),
    right: constant!(FinitePoint::try_new(Point::new(Dp::new(24.0), Dp::ZERO))),
};
const ROW_ENTRANCE_PER_COLUMN: Duration = Duration::from_millis(60);
const ROW_ENTRANCE_PER_ROW: Duration = Duration::from_millis(18);

const LEAVING: Tween = Tween {
    duration: Duration::from_millis(160),
    ..CROSSFADE
};
const LEAVING_SLIDE: SlideTowardDriver = SlideTowardDriver {
    left: constant!(FinitePoint::try_new(Point::new(Dp::new(-16.0), Dp::ZERO))),
    right: constant!(FinitePoint::try_new(Point::new(Dp::new(16.0), Dp::ZERO))),
};

struct SlideTowardDriver {
    left: FinitePoint,
    right: FinitePoint,
}

impl SlideTowardDriver {
    const fn of(&self, driver_side: DriverSide) -> FinitePoint {
        match driver_side {
            DriverSide::Left => self.left,
            DriverSide::Right => self.right,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct RowPlace {
    pub column: usize,
    pub row: usize,
}

pub(crate) fn row_entrance(place: RowPlace, driver_side: DriverSide) -> Transition {
    let delay = (ROW_ENTRANCE_PER_COLUMN.saturating_mul(whole_count(place.column)))
        .saturating_add(ROW_ENTRANCE_PER_ROW.saturating_mul(whole_count(place.row)));
    let entrance = Tween {
        delay,
        ..ROW_ENTRANCE
    };
    Transition {
        bounds: BoundsMotion::Instant,
        ..Transition::new(entrance)
            .enter(gone_by(ROW_ENTRANCE_SLIDE.of(driver_side)))
            .bounds_only()
    }
}

#[must_use]
pub fn launcher_presence(driver_side: DriverSide) -> Transition {
    Transition::new(CROSSFADE)
        .enter(Presence::fade())
        .exit_with(gone_by(LEAVING_SLIDE.of(driver_side)), LEAVING)
}

fn whole_count(count: usize) -> u32 {
    count.to_u32().unwrap_or(u32::MAX)
}
