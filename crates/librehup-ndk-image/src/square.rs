// SPDX-License-Identifier: GPL-3.0-only
use std::num::{NonZeroU32, TryFromIntError};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Size {
    pub width: NonZeroU32,
    pub height: NonZeroU32,
}

impl Size {
    pub(crate) fn shorter_side(self) -> NonZeroU32 {
        self.width.min(self.height)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Rect {
    pub left: u32,
    pub top: u32,
    pub right: u32,
    pub bottom: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Square {
    pub side: NonZeroU32,
    pub scaled: Size,
    pub crop: Rect,
}

impl Square {
    pub(crate) fn of(picture: Size, side: NonZeroU32) -> Result<Self, TryFromIntError> {
        let shorter = u64::from(picture.shorter_side().get());
        let scale = |length: NonZeroU32| {
            let scaled = (u64::from(length.get()) * u64::from(side.get()) + shorter / 2) / shorter;
            NonZeroU32::try_from(u32::try_from(scaled)?)
        };
        let scaled = Size {
            width: scale(picture.width)?,
            height: scale(picture.height)?,
        };
        let left = (scaled.width.get() - side.get()) / 2;
        let top = (scaled.height.get() - side.get()) / 2;
        Ok(Self {
            side,
            scaled,
            crop: Rect {
                left,
                top,
                right: left + side.get(),
                bottom: top + side.get(),
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU32;

    use super::{Rect, Size, Square};

    const fn pixels(count: u32) -> NonZeroU32 {
        match NonZeroU32::new(count) {
            Some(count) => count,
            None => panic!("a test length is zero"),
        }
    }

    const fn size(width: u32, height: u32) -> Size {
        Size {
            width: pixels(width),
            height: pixels(height),
        }
    }

    fn square(picture: Size, side: u32) -> Square {
        match Square::of(picture, pixels(side)) {
            Ok(square) => square,
            Err(error) => panic!("{error}"),
        }
    }

    #[test]
    fn a_wide_picture_keeps_its_middle_columns() {
        let square = square(size(400, 300), 150);

        assert_eq!(square.scaled, size(200, 150));
        assert_eq!(
            square.crop,
            Rect {
                left: 25,
                top: 0,
                right: 175,
                bottom: 150,
            }
        );
    }

    #[test]
    fn a_tall_picture_keeps_its_middle_rows() {
        let square = square(size(300, 400), 150);

        assert_eq!(square.scaled, size(150, 200));
        assert_eq!(
            square.crop,
            Rect {
                left: 0,
                top: 25,
                right: 150,
                bottom: 175,
            }
        );
    }

    #[test]
    fn a_square_picture_is_only_scaled() {
        let square = square(size(300, 300), 100);

        assert_eq!(square.scaled, size(100, 100));
        assert_eq!(
            square.crop,
            Rect {
                left: 0,
                top: 0,
                right: 100,
                bottom: 100,
            }
        );
    }

    #[test]
    fn the_longer_side_is_rounded_to_the_nearest_pixel() {
        assert_eq!(square(size(5, 3), 2).scaled, size(3, 2));
    }

    #[test]
    fn the_crop_is_a_square_inside_the_scaled_picture() {
        for width in 1..40 {
            for height in 1..40 {
                let picture = size(width, height);
                for side in 1..=picture.shorter_side().get() {
                    let Square { scaled, crop, .. } = square(picture, side);

                    assert_eq!(crop.right - crop.left, side, "{width}x{height} at {side}");
                    assert_eq!(crop.bottom - crop.top, side, "{width}x{height} at {side}");
                    assert!(
                        crop.right <= scaled.width.get(),
                        "{width}x{height} at {side}"
                    );
                    assert!(
                        crop.bottom <= scaled.height.get(),
                        "{width}x{height} at {side}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_picture_scaled_to_more_pixels_than_u32_counts_is_an_error() {
        assert!(Square::of(size(u32::MAX, 1), pixels(2)).is_err());
    }
}
