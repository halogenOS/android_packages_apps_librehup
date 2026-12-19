// SPDX-License-Identifier: GPL-3.0-only
use std::num::NonZeroU32;

use librehup_aap_media::Display as WireDisplay;
use librehup_projection_api::{VehicleVideo, VehicleVideoError};

#[derive(Clone, Debug, PartialEq)]
pub struct VehicleDisplay {
    pub video: VehicleVideo,
    pub frames_per_second: NonZeroU32,
}

impl VehicleDisplay {
    /// # Errors
    /// Returns an error when `display` describes no video that the vehicle can show.
    pub fn from_wire(display: &WireDisplay) -> Result<Self, VehicleVideoError> {
        Ok(Self {
            video: librehup_aap_session::vehicle_video(display)?,
            frames_per_second: display.frames_per_second,
        })
    }
}
