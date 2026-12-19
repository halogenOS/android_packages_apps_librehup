// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::numbers::whole_count;
use lavashell_core::prelude::{Density, Dp, Insets, NumberError, Rect};

use crate::WindowInsets;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct PixelInsets {
    pub left: u32,
    pub top: u32,
    pub right: u32,
    pub bottom: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PixelCutout {
    pub left: u32,
    pub top: u32,
    pub right: u32,
    pub bottom: u32,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PixelWindowInsets {
    pub visible: PixelInsets,
    pub stable: PixelInsets,
    pub cutouts: Vec<PixelCutout>,
    pub stable_cutouts: Vec<PixelCutout>,
}

impl WindowInsets {
    /// # Errors
    /// Returns an error for a length that is no pixel count at `density`.
    pub fn in_pixels(&self, density: Density) -> Result<PixelWindowInsets, NumberError> {
        let cutouts = |rects: &[Rect]| {
            (rects.iter())
                .map(|rect| cutout_pixels(*rect, density))
                .collect::<Result<Vec<_>, _>>()
        };
        Ok(PixelWindowInsets {
            visible: inset_pixels(self.visible, density)?,
            stable: inset_pixels(self.stable, density)?,
            cutouts: cutouts(&self.cutouts)?,
            stable_cutouts: cutouts(&self.stable_cutouts)?,
        })
    }
}

fn inset_pixels(insets: Insets, density: Density) -> Result<PixelInsets, NumberError> {
    Ok(PixelInsets {
        left: nearest_pixel(insets.left, density)?,
        top: nearest_pixel(insets.top, density)?,
        right: nearest_pixel(insets.right, density)?,
        bottom: nearest_pixel(insets.bottom, density)?,
    })
}

fn cutout_pixels(rect: Rect, density: Density) -> Result<PixelCutout, NumberError> {
    Ok(PixelCutout {
        left: nearest_pixel(rect.x, density)?,
        top: nearest_pixel(rect.y, density)?,
        right: nearest_pixel(rect.x + rect.width, density)?,
        bottom: nearest_pixel(rect.y + rect.height, density)?,
    })
}

fn nearest_pixel(length: Dp, density: Density) -> Result<u32, NumberError> {
    let pixels = whole_count(density.to_px(length).get().round())?;
    u32::try_from(pixels).map_err(NumberError::Count)
}
