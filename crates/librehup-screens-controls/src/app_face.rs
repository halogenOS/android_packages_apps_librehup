// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::fmt::{self, Debug, Formatter};

use lavashell_core::prelude::{Icon, Image};

#[derive(Clone)]
pub enum AppFace {
    Picture(Image),
    Glyph(&'static Icon),
}

impl AppFace {
    #[must_use]
    pub fn same_as(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Picture(picture), Self::Picture(other)) => picture.id() == other.id(),
            (Self::Glyph(glyph), Self::Glyph(other)) => std::ptr::eq(*glyph, *other),
            (Self::Picture(_), Self::Glyph(_)) | (Self::Glyph(_), Self::Picture(_)) => false,
        }
    }
}

impl Debug for AppFace {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Picture(_) => "a picture",
            Self::Glyph(_) => "a glyph",
        })
    }
}

#[must_use]
pub fn same_face(face: Option<&AppFace>, other: Option<&AppFace>) -> bool {
    match (face, other) {
        (Some(face), Some(other)) => face.same_as(other),
        (None, None) => true,
        (Some(_), None) | (None, Some(_)) => false,
    }
}
