// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error;
use std::fmt::{Display, Formatter};
use std::num::NonZeroU32;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PixelSize {
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PixelRect {
    pub left: u32,
    pub top: u32,
    pub width: u32,
    pub height: u32,
}

impl PixelRect {
    fn inset(self, insets: PixelInsets) -> Option<Self> {
        let across = insets.left.checked_add(insets.right)?;
        let down = insets.top.checked_add(insets.bottom)?;
        let inner = Self {
            left: self.left.checked_add(insets.left)?,
            top: self.top.checked_add(insets.top)?,
            width: self.width.checked_sub(across)?,
            height: self.height.checked_sub(down)?,
        };
        (inner.width > 0 && inner.height > 0).then_some(inner)
    }

    #[must_use]
    pub fn lies_within(self, frame: PixelSize) -> bool {
        let right = self.left.checked_add(self.width);
        let bottom = self.top.checked_add(self.height);
        right.is_some_and(|right| right <= frame.width)
            && bottom.is_some_and(|bottom| bottom <= frame.height)
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct PixelInsets {
    pub top: u32,
    pub right: u32,
    pub bottom: u32,
    pub left: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PixelAspectRatio(f64);

impl Eq for PixelAspectRatio {}

impl PixelAspectRatio {
    /// # Errors
    /// Returns an error for a ratio that is not finite or not above zero.
    pub fn new(ratio: f64) -> Result<Self, VehicleVideoError> {
        (ratio.is_finite() && ratio > 0.0)
            .then_some(Self(ratio))
            .ok_or(VehicleVideoError::PixelAspectRatio(ratio))
    }

    #[must_use]
    pub fn from_fraction((numerator, denominator): (NonZeroU32, NonZeroU32)) -> Self {
        Self(f64::from(numerator.get()) / f64::from(denominator.get()))
    }

    #[must_use]
    pub const fn as_f64(self) -> f64 {
        self.0
    }

    #[must_use]
    pub fn square_pixels(self) -> (f64, f64) {
        (self.0.max(1.0), self.0.recip().max(1.0))
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ContentInsets {
    pub now: PixelInsets,
    pub stable: Option<PixelInsets>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VehicleVideo {
    frame: PixelSize,
    shown: PixelRect,
    content: PixelRect,
    stable_content: Option<PixelRect>,
    vehicle_ui: Arc<[PixelRect]>,
    dpi: NonZeroU32,
    pixel_aspect_ratio: PixelAspectRatio,
}

impl VehicleVideo {
    /// # Errors
    /// Returns an error for an empty frame, an empty shown area, a shown area or the UI of the
    /// vehicle that does not lie within the frame, an empty content area or a density of zero.
    pub fn new(
        frame: PixelSize,
        shown: PixelRect,
        insets: ContentInsets,
        vehicle_ui: Vec<PixelRect>,
        dpi: u32,
        pixel_aspect_ratio: PixelAspectRatio,
    ) -> Result<Self, VehicleVideoError> {
        if frame.width == 0 || frame.height == 0 {
            return Err(VehicleVideoError::EmptyFrame);
        }
        if shown.width == 0 || shown.height == 0 {
            return Err(VehicleVideoError::EmptyShownArea);
        }
        if !shown.lies_within(frame) {
            return Err(VehicleVideoError::ShownAreaOutsideFrame);
        }
        if let Some(outside) = vehicle_ui.iter().find(|part| !part.lies_within(frame)) {
            return Err(VehicleVideoError::VehicleUiOutsideFrame(*outside));
        }
        let content = shown
            .inset(insets.now)
            .ok_or(VehicleVideoError::EmptyContent)?;
        let stable_content = (insets.stable)
            .map(|stable| {
                shown
                    .inset(stable)
                    .ok_or(VehicleVideoError::EmptyStableContent)
            })
            .transpose()?;
        let dpi = NonZeroU32::new(dpi).ok_or(VehicleVideoError::NoDensity)?;
        Ok(Self {
            frame,
            shown,
            content,
            stable_content,
            vehicle_ui: vehicle_ui.into(),
            dpi,
            pixel_aspect_ratio,
        })
    }

    #[must_use]
    pub const fn frame(&self) -> PixelSize {
        self.frame
    }

    #[must_use]
    pub const fn shown(&self) -> PixelRect {
        self.shown
    }

    #[must_use]
    pub const fn content(&self) -> PixelRect {
        self.content
    }

    #[must_use]
    pub const fn stable_content(&self) -> Option<PixelRect> {
        self.stable_content
    }

    #[must_use]
    pub fn vehicle_ui(&self) -> &[PixelRect] {
        &self.vehicle_ui
    }

    #[must_use]
    pub const fn dpi(&self) -> NonZeroU32 {
        self.dpi
    }

    #[must_use]
    pub const fn pixel_aspect_ratio(&self) -> PixelAspectRatio {
        self.pixel_aspect_ratio
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum VehicleVideoError {
    EmptyFrame,
    EmptyShownArea,
    ShownAreaOutsideFrame,
    EmptyContent,
    EmptyStableContent,
    VehicleUiOutsideFrame(PixelRect),
    NoDensity,
    PixelAspectRatio(f64),
}

impl Display for VehicleVideoError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EmptyFrame => formatter.write_str("the video frame of the vehicle is empty"),
            Self::EmptyShownArea => {
                formatter.write_str("the vehicle shows an empty area of the video")
            }
            Self::ShownAreaOutsideFrame => {
                formatter.write_str("the vehicle shows an area that lies outside the video frame")
            }
            Self::EmptyContent => formatter.write_str("the content area of the vehicle is empty"),
            Self::EmptyStableContent => {
                formatter.write_str("the stable content area of the vehicle is empty")
            }
            Self::VehicleUiOutsideFrame(part) => write!(
                formatter,
                "the vehicle draws its UI on {}x{} at {},{}, outside the video frame",
                part.width, part.height, part.left, part.top
            ),
            Self::NoDensity => formatter.write_str("the vehicle reported a density of zero"),
            Self::PixelAspectRatio(ratio) => {
                write!(formatter, "{ratio} is not a pixel aspect ratio")
            }
        }
    }
}

impl Error for VehicleVideoError {}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VehicleTouch {
    pub action: TouchAction,
    pub pointer: u32,
    pub position: FramePosition,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FramePosition {
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TouchAction {
    Down,
    PointerDown,
    Move,
    PointerUp,
    Up,
    Cancel,
}
