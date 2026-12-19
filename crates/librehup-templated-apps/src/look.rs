// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use crate::ImageKey;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TemplateColor {
    Default,
    Primary,
    Secondary,
    Red,
    Green,
    Blue,
    Yellow,
    Custom { light: u32, dark: u32 },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StandardIcon {
    Back,
    Alert,
    AppIcon,
    Error,
    Pan,
    ComposeMessage,
    MediaPlayback,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum IconImage {
    Standard(StandardIcon),
    Picture(ImageKey),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TemplateIcon {
    pub image: IconImage,
    pub tint: Option<TemplateColor>,
}

impl TemplateIcon {
    #[must_use]
    pub const fn standard(icon: StandardIcon) -> Self {
        Self {
            image: IconImage::Standard(icon),
            tint: None,
        }
    }

    #[must_use]
    pub const fn picture(image: ImageKey) -> Self {
        Self {
            image: IconImage::Picture(image),
            tint: None,
        }
    }
}
