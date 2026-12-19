// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use lavashell_core::prelude::{
    Dp, DragPhase, InputTime, Point, PointerId, PointerInput, PointerPhase, TransformInput,
};
use librehup_templated_apps::MapGesture;

const TOUCH_SLOP: Dp = Dp::new(8.0);
const LEAST_FLING_DP_PER_SECOND: f64 = 50.0;

#[derive(Clone, Copy, Debug)]
struct Finger {
    pointer: PointerId,
    down: Point,
    last: Point,
    last_time: Option<InputTime>,
    velocity: (f64, f64),
    moving: bool,
    pinched: bool,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct MapGestureReader {
    finger: Option<Finger>,
    pinch: Option<f64>,
}

impl MapGestureReader {
    pub(crate) fn read(&mut self, input: PointerInput, pixels_per_dp: f64) -> Option<MapGesture> {
        match input.phase {
            PointerPhase::Pressed => {
                if self.finger.is_none() {
                    self.finger = Some(Finger {
                        pointer: input.pointer,
                        down: input.position,
                        last: input.position,
                        last_time: input.time,
                        velocity: (0.0, 0.0),
                        moving: false,
                        pinched: false,
                    });
                }
                None
            }
            PointerPhase::Moved => self.moved(input, pixels_per_dp),
            PointerPhase::Released => self.released(input, pixels_per_dp),
            PointerPhase::Cancelled => {
                self.finger = None;
                None
            }
        }
    }

    fn moved(&mut self, input: PointerInput, pixels_per_dp: f64) -> Option<MapGesture> {
        let finger = self
            .finger
            .as_mut()
            .filter(|finger| finger.pointer == input.pointer)?;
        let (dx, dy) = (
            input.position.x - finger.last.x,
            input.position.y - finger.last.y,
        );
        if let (Some(before), Some(now)) = (finger.last_time, input.time)
            && let Some(elapsed) = now
                .0
                .checked_sub(before.0)
                .filter(|elapsed| !elapsed.is_zero())
        {
            finger.velocity = (per_second(dx, elapsed), per_second(dy, elapsed));
        }
        let from_down = (
            input.position.x - finger.down.x,
            input.position.y - finger.down.y,
        );
        finger.moving |= from_down.0.abs() > TOUCH_SLOP || from_down.1.abs() > TOUCH_SLOP;
        if !finger.moving || finger.pinched {
            return None;
        }
        finger.last = input.position;
        finger.last_time = input.time;
        Some(MapGesture::Scroll {
            dx: -dx.get() * pixels_per_dp,
            dy: -dy.get() * pixels_per_dp,
        })
    }

    fn released(&mut self, input: PointerInput, pixels_per_dp: f64) -> Option<MapGesture> {
        let finger = self
            .finger
            .filter(|finger| finger.pointer == input.pointer)?;
        self.finger = None;
        if finger.pinched {
            return None;
        }
        if !finger.moving {
            return Some(MapGesture::Click {
                x: input.position.x.get() * pixels_per_dp,
                y: input.position.y.get() * pixels_per_dp,
            });
        }
        let (vx, vy) = finger.velocity;
        (vx.hypot(vy) >= LEAST_FLING_DP_PER_SECOND).then_some(MapGesture::Fling {
            vx: vx * pixels_per_dp,
            vy: vy * pixels_per_dp,
        })
    }

    pub(crate) fn transform(
        &mut self,
        input: TransformInput,
        pixels_per_dp: f64,
    ) -> Option<MapGesture> {
        match input.phase {
            DragPhase::Started => {
                self.pinch = Some(input.scale);
                if let Some(finger) = &mut self.finger {
                    finger.pinched = true;
                }
                None
            }
            DragPhase::Moved => {
                let last = self.pinch.replace(input.scale).filter(|last| *last > 0.0)?;
                Some(MapGesture::Scale {
                    focus_x: input.focal.x.get() * pixels_per_dp,
                    focus_y: input.focal.y.get() * pixels_per_dp,
                    factor: input.scale / last,
                })
            }
            DragPhase::Ended | DragPhase::Cancelled => {
                self.pinch = None;
                None
            }
        }
    }
}

fn per_second(moved: Dp, elapsed: Duration) -> f64 {
    moved.get() / elapsed.as_secs_f64()
}
