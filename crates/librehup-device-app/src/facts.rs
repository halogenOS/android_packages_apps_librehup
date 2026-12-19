// SPDX-License-Identifier: GPL-3.0-only
use std::num::NonZeroU32;

use librehup_aap_media::{Rect, VideoFocusMode};
use librehup_projection_api::{PixelAspectRatio, VehicleDisplay, VehicleScreen};

#[must_use]
pub const fn display_of(mode: VideoFocusMode) -> Option<VehicleDisplay> {
    match mode.holds_focus() {
        Some(true) => Some(VehicleDisplay::Device),
        Some(false) => Some(VehicleDisplay::OwnScreen),
        None => None,
    }
}

#[must_use]
pub fn screen_of(shown: Rect, pixel_aspect_ratio: PixelAspectRatio) -> Option<VehicleScreen> {
    Some(VehicleScreen {
        width: NonZeroU32::new(shown.right.checked_sub(shown.left)?)?,
        height: NonZeroU32::new(shown.bottom.checked_sub(shown.top)?)?,
        pixel_aspect_ratio,
    })
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU32;

    use librehup_aap_media::{Rect, VideoFocusMode};
    use librehup_projection_api::{PixelAspectRatio, VehicleDisplay, VehicleScreen};

    use super::{display_of, screen_of};

    #[test]
    fn the_video_focus_mode_gives_the_vehicle_display() {
        for mode in [
            VideoFocusMode::Projected,
            VideoFocusMode::ProjectedWithoutInput,
        ] {
            assert_eq!(display_of(mode), Some(VehicleDisplay::Device));
        }
        for mode in [VideoFocusMode::Native, VideoFocusMode::NativeTransient] {
            assert_eq!(display_of(mode), Some(VehicleDisplay::OwnScreen));
        }
        assert_eq!(display_of(VideoFocusMode::Unknown(9)), None);
    }

    #[test]
    fn the_vehicle_screen_is_the_size_of_the_part_that_shows_the_device() {
        let shown = |left, top, right, bottom| Rect {
            left,
            top,
            right,
            bottom,
        };

        let Ok(wide_pixels) = PixelAspectRatio::new(1.5) else {
            panic!("1.5 is a ratio");
        };

        assert_eq!(
            screen_of(shown(80, 0, 1280, 720), wide_pixels),
            (NonZeroU32::new(1200).zip(NonZeroU32::new(720))).map(|(width, height)| {
                VehicleScreen {
                    width,
                    height,
                    pixel_aspect_ratio: wide_pixels,
                }
            })
        );
        assert_eq!(screen_of(shown(80, 0, 80, 720), wide_pixels), None);
        assert_eq!(screen_of(shown(80, 720, 1280, 0), wide_pixels), None);
    }
}
