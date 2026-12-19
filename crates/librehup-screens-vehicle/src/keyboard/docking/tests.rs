// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::{Dp, DragPhase, NonNegativeDp, NumberError, Point, TransformInput};
use lavashell_keyboard::{Dock, Placement, Side};
use librehup_settings_core::KeyboardPosition;
use librehup_vehicle_apps::DriverSide;

use super::{DOCK_WIDTH, Docking, PINCH_DOCKS, SPREAD_UNDOCKS, pinched_position};

const MARGIN: f64 = 16.0;

fn gesture(phase: DragPhase, scale: f64) -> TransformInput {
    TransformInput {
        focal: Point::default(),
        scale,
        phase,
    }
}

fn docked_on_the_right() -> Result<Placement, NumberError> {
    Ok(Placement::Docked(Dock {
        side: Side::Right,
        width: DOCK_WIDTH,
        margin: NonNegativeDp::saturating(Dp::new(MARGIN))?,
    }))
}

#[test]
fn a_pinch_that_ends_small_enough_asks_to_dock_the_panel() {
    assert_eq!(
        pinched_position(gesture(DragPhase::Ended, PINCH_DOCKS)),
        Some(KeyboardPosition::DriverSide)
    );
}

#[test]
fn a_spread_that_ends_large_enough_asks_to_lay_the_panel_across_the_bottom() {
    assert_eq!(
        pinched_position(gesture(DragPhase::Ended, SPREAD_UNDOCKS)),
        Some(KeyboardPosition::FullWidth)
    );
}

#[test]
fn a_gesture_between_the_thresholds_or_still_moving_asks_for_nothing() {
    for scale in [1.0, 0.9] {
        assert_eq!(pinched_position(gesture(DragPhase::Ended, scale)), None);
    }
    for phase in [DragPhase::Started, DragPhase::Moved, DragPhase::Cancelled] {
        assert_eq!(pinched_position(gesture(phase, 0.5)), None, "{phase:?}");
    }
}

#[test]
fn the_chosen_position_places_the_panel_on_the_side_of_the_driver_or_across_the_bottom()
-> Result<(), NumberError> {
    let docking = Docking::new(KeyboardPosition::FullWidth);
    docking.arrange(DriverSide::Right, Dp::new(MARGIN))?;
    assert_eq!(docking.placement().peek(), Placement::FullWidth);

    docking.choose(KeyboardPosition::DriverSide);
    assert_eq!(docking.placement().peek(), docked_on_the_right()?);

    docking.choose(KeyboardPosition::FullWidth);
    assert_eq!(docking.placement().peek(), Placement::FullWidth);
    Ok(())
}
