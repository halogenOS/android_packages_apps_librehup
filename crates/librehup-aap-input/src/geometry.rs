// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Size {
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Rectangle {
    pub left: u32,
    pub top: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct VideoGeometry {
    frame: Size,
    shown: Rectangle,
}

impl VideoGeometry {
    /// # Errors
    /// Rejects empty dimensions and a shown rectangle that is not inside the frame.
    pub fn new(frame: Size, shown: Rectangle) -> Result<Self, GeometryError> {
        if frame.width == 0 || frame.height == 0 {
            return Err(GeometryError::EmptyFrame);
        }
        if shown.width == 0 || shown.height == 0 {
            return Err(GeometryError::EmptyShownArea);
        }
        let right = shown.left.checked_add(shown.width);
        let bottom = shown.top.checked_add(shown.height);
        if right.is_none_or(|right| right > frame.width)
            || bottom.is_none_or(|bottom| bottom > frame.height)
        {
            return Err(GeometryError::ShownAreaOutsideFrame);
        }
        Ok(Self { frame, shown })
    }

    #[must_use]
    pub fn position(self, x: u32, y: u32) -> Option<Position> {
        if x > self.shown.width || y > self.shown.height {
            return None;
        }
        Some(Position {
            x: f64::from(self.shown.left + x) / f64::from(self.frame.width),
            y: f64::from(self.shown.top + y) / f64::from(self.frame.height),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Position {
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GeometryError {
    EmptyFrame,
    EmptyShownArea,
    ShownAreaOutsideFrame,
}

impl Display for GeometryError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EmptyFrame => formatter.write_str("encoded frame dimensions must be nonzero"),
            Self::EmptyShownArea => formatter.write_str("shown area dimensions must be nonzero"),
            Self::ShownAreaOutsideFrame => {
                formatter.write_str("shown area must fit inside the encoded frame")
            }
        }
    }
}

impl StdError for GeometryError {}
