// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::num::{NonZeroU32, TryFromIntError};
use std::time::{Duration, Instant};

use lavashell_aosp::{
    AospHost, AppFrames, HostConfiguration, HostDisplay, HostScreen, LayoutSize, MotionEvent,
    TouchAction, TouchPointer, TouchPositions,
};
use lavashell_core::platform::AnimationSpeed;
use lavashell_core::prelude::{InputTime, NumberError, PointerKind, Px};
use librehup_projection_api::{self as projection, VehicleTouch, VehicleVideo};
use librehup_screens_vehicle::Projection;

const VEHICLE_TOUCHSCREEN: i64 = 0;

#[derive(Clone, Copy)]
pub(crate) struct VehicleDisplay {
    pub(crate) display: HostDisplay,
    pub(crate) layout_size: LayoutSize,
}

impl VehicleDisplay {
    pub(crate) fn new(
        projection: &Projection,
        frames_per_second: NonZeroU32,
    ) -> Result<Self, NumberError> {
        let (frame, viewport) = (projection.video().frame(), projection.viewport());
        Ok(Self {
            display: HostDisplay {
                width: Px::new(f64::from(frame.width)),
                height: Px::new(f64::from(frame.height)),
                density: viewport.density,
                refresh: Some(Duration::from_secs(1) / frames_per_second.get()),
            },
            layout_size: LayoutSize::try_new(viewport.size)?,
        })
    }

    pub(crate) fn start_host(
        self,
        configuration: HostConfiguration,
        animation_speed: AnimationSpeed,
        epoch: Instant,
    ) -> (AospHost, HostScreen, AppFrames) {
        let (host, screen, frames) =
            AospHost::with_app_frames(self.display, configuration, animation_speed, epoch);
        screen.set_layout_size(Some(self.layout_size));
        (host, screen, frames)
    }

    pub(crate) fn show_on(self, screen: &HostScreen) {
        screen.set_layout_size(Some(self.layout_size));
        screen.display_changed(self.display);
    }
}

pub(crate) fn convert_vehicle_touch(
    touch: VehicleTouch,
    video: &VehicleVideo,
    time: InputTime,
) -> Result<MotionEvent, VehicleTouchError> {
    let id = i32::try_from(touch.pointer).map_err(|source| VehicleTouchError::PointerId {
        pointer: touch.pointer,
        source,
    })?;
    let frame = video.frame();
    let pointer = TouchPointer {
        id,
        kind: PointerKind::Finger,
        x: Px::new(touch.position.x * f64::from(frame.width)),
        y: Px::new(touch.position.y * f64::from(frame.height)),
    };
    let action = match touch.action {
        projection::TouchAction::Down | projection::TouchAction::PointerDown => {
            TouchAction::Down { time, pointer }
        }
        projection::TouchAction::Move => TouchAction::Move {
            history: Vec::new(),
            current: TouchPositions {
                time,
                pointers: vec![pointer],
            },
        },
        projection::TouchAction::PointerUp | projection::TouchAction::Up => {
            TouchAction::Up { time, pointer }
        }
        projection::TouchAction::Cancel => TouchAction::Cancel(vec![id]),
    };
    Ok(MotionEvent::touch(VEHICLE_TOUCHSCREEN, action))
}

#[derive(Debug)]
pub enum VehicleTouchError {
    PointerId {
        pointer: u32,
        source: TryFromIntError,
    },
}

impl Display for VehicleTouchError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::PointerId { pointer, .. } => write!(
                formatter,
                "the vehicle reported pointer {pointer}, which does not fit a touch id"
            ),
        }
    }
}

impl StdError for VehicleTouchError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::PointerId { source, .. } => Some(source),
        }
    }
}
