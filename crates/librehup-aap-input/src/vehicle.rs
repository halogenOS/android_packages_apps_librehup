// SPDX-License-Identifier: GPL-3.0-only
use librehup_projection_api::{FramePosition, TouchAction as VehicleTouchAction, VehicleTouch};

use crate::{PointerEvent, TouchAction};

#[must_use]
pub fn vehicle_touch(event: PointerEvent) -> VehicleTouch {
    VehicleTouch {
        action: vehicle_touch_action(event.action),
        pointer: event.pointer_id,
        position: FramePosition {
            x: event.position.x,
            y: event.position.y,
        },
    }
}

const fn vehicle_touch_action(action: TouchAction) -> VehicleTouchAction {
    match action {
        TouchAction::Down => VehicleTouchAction::Down,
        TouchAction::PointerDown => VehicleTouchAction::PointerDown,
        TouchAction::Move => VehicleTouchAction::Move,
        TouchAction::PointerUp => VehicleTouchAction::PointerUp,
        TouchAction::Up => VehicleTouchAction::Up,
        TouchAction::Cancel => VehicleTouchAction::Cancel,
    }
}
