// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::cell::Cell;

use lavashell_core::constant;
use lavashell_core::prelude::{Dp, DragPhase, NonNegativeDp, NumberError, State, TransformInput};
use lavashell_keyboard::{Dock, Placement, Side};
use librehup_settings_core::KeyboardPosition;
use librehup_vehicle_apps::DriverSide;

#[cfg(test)]
mod tests;

const DOCK_WIDTH: NonNegativeDp = constant!(NonNegativeDp::try_new(Dp::new(640.0)));

const PINCH_DOCKS: f64 = 0.8;
const SPREAD_UNDOCKS: f64 = 1.25;

pub(super) struct Docking {
    placement: State<Placement>,
    position: Cell<KeyboardPosition>,
    dock: Cell<Dock>,
}

impl Docking {
    pub(super) fn new(chosen: KeyboardPosition) -> Self {
        let dock = Dock {
            side: Side::Left,
            width: DOCK_WIDTH,
            margin: NonNegativeDp::ZERO,
        };
        let docking = Self {
            placement: State::new(Placement::FullWidth),
            position: Cell::new(chosen),
            dock: Cell::new(dock),
        };
        docking.place();
        docking
    }

    pub(super) fn placement(&self) -> State<Placement> {
        self.placement.clone()
    }

    pub(super) fn choose(&self, chosen: KeyboardPosition) {
        if self.position.replace(chosen) != chosen {
            self.place();
        }
    }

    pub(super) fn arrange(&self, driver_side: DriverSide, margin: Dp) -> Result<(), NumberError> {
        let side = match driver_side {
            DriverSide::Left => Side::Left,
            DriverSide::Right => Side::Right,
        };
        self.dock.set(Dock {
            side,
            width: DOCK_WIDTH,
            margin: NonNegativeDp::saturating(margin)?,
        });
        self.place();
        Ok(())
    }

    fn place(&self) {
        self.placement.set_if_changed(match self.position.get() {
            KeyboardPosition::FullWidth => Placement::FullWidth,
            KeyboardPosition::DriverSide => Placement::Docked(self.dock.get()),
        });
    }
}

pub(super) fn pinched_position(input: TransformInput) -> Option<KeyboardPosition> {
    if input.phase != DragPhase::Ended {
        None
    } else if input.scale <= PINCH_DOCKS {
        Some(KeyboardPosition::DriverSide)
    } else if input.scale >= SPREAD_UNDOCKS {
        Some(KeyboardPosition::FullWidth)
    } else {
        None
    }
}
