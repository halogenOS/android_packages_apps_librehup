// SPDX-License-Identifier: GPL-3.0-only
use std::num::NonZeroU32;

use crate::PixelAspectRatio;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct VehicleScreen {
    pub width: NonZeroU32,
    pub height: NonZeroU32,
    pub pixel_aspect_ratio: PixelAspectRatio,
}

impl VehicleScreen {
    #[must_use]
    pub fn aspect_ratio(self) -> f64 {
        f64::from(self.width.get()) * self.pixel_aspect_ratio.as_f64()
            / f64::from(self.height.get())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VehicleDisplay {
    Device,
    OwnScreen,
}
