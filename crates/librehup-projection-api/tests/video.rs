// SPDX-License-Identifier: GPL-3.0-only
use std::num::NonZeroU32;

use librehup_projection_api::{
    ContentInsets, PixelAspectRatio, PixelInsets, PixelRect, PixelSize, VehicleVideo,
    VehicleVideoError,
};

const FRAME: PixelSize = PixelSize {
    width: 1280,
    height: 720,
};

const SHOWN: PixelRect = PixelRect {
    left: 40,
    top: 0,
    width: 1200,
    height: 720,
};

fn square() -> Result<PixelAspectRatio, VehicleVideoError> {
    PixelAspectRatio::new(1.0)
}

fn video(shown: PixelRect, now: PixelInsets, dpi: u32) -> Result<VehicleVideo, VehicleVideoError> {
    let insets = ContentInsets { now, stable: None };
    VehicleVideo::new(FRAME, shown, insets, Vec::new(), dpi, square()?)
}

#[test]
fn the_content_area_is_the_shown_area_without_the_content_insets() -> Result<(), VehicleVideoError>
{
    let insets = PixelInsets {
        top: 20,
        right: 10,
        bottom: 0,
        left: 30,
    };
    let video = video(SHOWN, insets, 160)?;

    let content = PixelRect {
        left: 70,
        top: 20,
        width: 1160,
        height: 700,
    };
    assert_eq!(video.content(), content);
    assert_eq!(video.stable_content(), None);
    Ok(())
}

#[test]
fn the_stable_content_area_is_the_shown_area_without_the_stable_insets()
-> Result<(), VehicleVideoError> {
    let insets = ContentInsets {
        now: PixelInsets {
            top: 80,
            ..PixelInsets::default()
        },
        stable: Some(PixelInsets {
            left: 100,
            ..PixelInsets::default()
        }),
    };
    let button = PixelRect {
        left: 1180,
        top: 20,
        width: 60,
        height: 60,
    };

    let video = VehicleVideo::new(FRAME, SHOWN, insets, vec![button], 160, square()?)?;

    let stable = PixelRect {
        left: 140,
        top: 0,
        width: 1100,
        height: 720,
    };
    assert_eq!(video.stable_content(), Some(stable));
    assert_eq!(video.content().top, 80);
    assert_eq!(video.shown(), SHOWN);
    assert_eq!(video.vehicle_ui(), [button]);
    Ok(())
}

#[test]
fn a_shown_area_past_the_frame_an_empty_content_area_and_no_density_are_refused()
-> Result<(), VehicleVideoError> {
    let past = PixelRect { left: 120, ..SHOWN };
    let covering = PixelInsets {
        left: 600,
        right: 600,
        ..PixelInsets::default()
    };
    let empty = PixelSize { width: 0, ..FRAME };
    let none = PixelInsets::default();
    let outside = PixelRect {
        left: 1270,
        top: 0,
        width: 20,
        height: 20,
    };
    let unstable = ContentInsets {
        now: none,
        stable: Some(covering),
    };

    let refused = [
        (
            VehicleVideo::new(
                empty,
                SHOWN,
                ContentInsets::default(),
                Vec::new(),
                160,
                square()?,
            ),
            VehicleVideoError::EmptyFrame,
        ),
        (
            video(past, none, 160),
            VehicleVideoError::ShownAreaOutsideFrame,
        ),
        (video(SHOWN, covering, 160), VehicleVideoError::EmptyContent),
        (
            VehicleVideo::new(FRAME, SHOWN, unstable, Vec::new(), 160, square()?),
            VehicleVideoError::EmptyStableContent,
        ),
        (
            VehicleVideo::new(
                FRAME,
                SHOWN,
                ContentInsets::default(),
                vec![outside],
                160,
                square()?,
            ),
            VehicleVideoError::VehicleUiOutsideFrame(outside),
        ),
        (video(SHOWN, none, 0), VehicleVideoError::NoDensity),
    ];
    for (video, error) in refused {
        assert_eq!(video, Err(error));
    }
    Ok(())
}

#[test]
fn only_the_longer_side_of_a_pixel_spans_more_than_one_square_pixel()
-> Result<(), VehicleVideoError> {
    assert_eq!(PixelAspectRatio::new(1.25)?.square_pixels(), (1.25, 1.0));
    assert_eq!(PixelAspectRatio::new(0.5)?.square_pixels(), (1.0, 2.0));
    assert_eq!(square()?.square_pixels(), (1.0, 1.0));
    for ratio in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert!(PixelAspectRatio::new(ratio).is_err(), "{ratio}");
    }
    Ok(())
}

#[test]
fn a_fraction_of_whole_numbers_gives_the_ratio_of_its_quotient() -> Result<(), VehicleVideoError> {
    let whole =
        |value: u32| NonZeroU32::new(value).unwrap_or_else(|| panic!("{value} is above zero"));
    assert_eq!(
        PixelAspectRatio::from_fraction((whole(15_000), whole(10_000))),
        PixelAspectRatio::new(1.5)?
    );
    assert_eq!(
        PixelAspectRatio::from_fraction((whole(1), whole(u32::MAX))).as_f64(),
        1.0 / f64::from(u32::MAX)
    );
    Ok(())
}
