// SPDX-License-Identifier: GPL-3.0-only
use std::num::NonZeroU32;

use lavashell_core::prelude::{
    ColorScheme, Density, Dp, Insets, NumberError, Px, Rect, Size, Viewport,
};
use librehup_projection_api::{PixelRect, VehicleVideo};
use librehup_templated_apps::VehicleDisplay;
use num_traits::ToPrimitive;

#[derive(Clone, Debug, PartialEq)]
pub struct Projection {
    video: VehicleVideo,
    density: Density,
}

impl Projection {
    /// # Errors
    /// Returns an error when the density of the vehicle does not convert.
    pub fn new(video: VehicleVideo) -> Result<Self, NumberError> {
        let density = Density::from_dpi(f64::from(video.dpi().get()))?;
        Ok(Self { video, density })
    }

    #[must_use]
    pub const fn video(&self) -> &VehicleVideo {
        &self.video
    }

    #[must_use]
    pub fn viewport(&self) -> Viewport {
        let frame = self.video.frame();
        let (width, height) = self.dp(f64::from(frame.width), f64::from(frame.height));
        Viewport::new(Size::new(width, height), self.density)
    }

    pub(crate) fn shown(&self) -> Rect {
        self.rect(self.video.shown())
    }

    pub(crate) fn content(&self) -> Rect {
        self.rect(self.video.content())
    }

    pub(crate) fn stable_content(&self) -> Option<Rect> {
        self.video.stable_content().map(|stable| self.rect(stable))
    }

    pub(crate) fn vehicle_ui(&self) -> impl Iterator<Item = Rect> + '_ {
        self.video.vehicle_ui().iter().map(|part| self.rect(*part))
    }

    pub(crate) fn content_size(&self) -> Size {
        self.content().size()
    }

    #[must_use]
    pub fn vehicle_display(&self, scheme: ColorScheme) -> Option<VehicleDisplay> {
        let size = self.content_size();
        let whole = |side: Dp| side.get().floor().to_u32().and_then(NonZeroU32::new);
        Some(VehicleDisplay {
            width_dp: whole(size.width)?,
            height_dp: whole(size.height)?,
            density_dpi: self.dpi(),
            night_mode: scheme == ColorScheme::Dark,
        })
    }

    pub(crate) fn shown_margins(&self) -> Insets {
        between(Rect::from_size(self.viewport().size), self.shown())
    }

    pub(crate) fn content_margins(&self) -> Insets {
        between(self.shown(), self.content())
    }

    pub(crate) const fn density(&self) -> Density {
        self.density
    }

    pub(crate) const fn dpi(&self) -> NonZeroU32 {
        self.video.dpi()
    }

    fn rect(&self, pixels: PixelRect) -> Rect {
        let (x, y) = self.dp(f64::from(pixels.left), f64::from(pixels.top));
        let (width, height) = self.dp(f64::from(pixels.width), f64::from(pixels.height));
        Rect::new(x, y, width, height)
    }

    fn dp(&self, x: f64, y: f64) -> (Dp, Dp) {
        let (across, down) = self.video.pixel_aspect_ratio().square_pixels();
        let to_dp = |pixels| self.density.to_dp(Px::new(pixels));
        (to_dp(x * across), to_dp(y * down))
    }
}

pub(crate) fn between(outer: Rect, inner: Rect) -> Insets {
    Insets {
        top: inner.y - outer.y,
        right: outer.x + outer.width - inner.x - inner.width,
        bottom: outer.y + outer.height - inner.y - inner.height,
        left: inner.x - outer.x,
    }
}
