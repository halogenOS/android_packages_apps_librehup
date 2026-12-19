// SPDX-License-Identifier: GPL-3.0-only
use librehup_aap_media::{Display, Insets, Rect};
use librehup_projection_api::{
    ContentInsets, PixelAspectRatio, PixelInsets, PixelRect, PixelSize, VehicleVideo,
    VehicleVideoError,
};

/// # Errors
/// Returns an error when `display` describes no video that the vehicle can show.
pub fn vehicle_video(display: &Display) -> Result<VehicleVideo, VehicleVideoError> {
    let shown = pixel_rect(display.shown).ok_or(VehicleVideoError::EmptyShownArea)?;
    let frame = PixelSize {
        width: display.frame.width,
        height: display.frame.height,
    };
    let ratio = PixelAspectRatio::from_fraction(display.pixel_aspect_ratio.as_fraction());
    let insets = ContentInsets {
        now: pixel_insets(display.content_insets),
        stable: display.stable_insets.map(pixel_insets),
    };
    let vehicle_ui = (display.cutout.iter())
        .chain(&display.receiver_elements)
        .filter_map(|drawn| pixel_rect(*drawn))
        .filter(|drawn| drawn.lies_within(frame))
        .collect();
    VehicleVideo::new(frame, shown, insets, vehicle_ui, display.density, ratio)
}

fn pixel_rect(rect: Rect) -> Option<PixelRect> {
    let size = rect.size()?;
    Some(PixelRect {
        left: rect.left,
        top: rect.top,
        width: size.width,
        height: size.height,
    })
}

const fn pixel_insets(insets: Insets) -> PixelInsets {
    PixelInsets {
        top: insets.top,
        right: insets.right,
        bottom: insets.bottom,
        left: insets.left,
    }
}
