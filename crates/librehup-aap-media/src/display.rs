// SPDX-License-Identifier: GPL-3.0-only
use std::num::NonZeroU32;

use crate::wire::{self, VideoConfiguration};

const SQUARE_PIXEL_ASPECT_RATIO_E4: NonZeroU32 = NonZeroU32::MIN.saturating_add(9_999);

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Insets {
    pub top: u32,
    pub bottom: u32,
    pub left: u32,
    pub right: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Rect {
    pub left: u32,
    pub top: u32,
    pub right: u32,
    pub bottom: u32,
}

impl Rect {
    #[must_use]
    pub fn size(self) -> Option<Size> {
        Some(Size {
            width: self.right.checked_sub(self.left)?,
            height: self.bottom.checked_sub(self.top)?,
        })
    }

    fn inset(self, insets: Insets) -> Option<Self> {
        let inner = Self {
            left: self.left.checked_add(insets.left)?,
            top: self.top.checked_add(insets.top)?,
            right: self.right.checked_sub(insets.right)?,
            bottom: self.bottom.checked_sub(insets.bottom)?,
        };
        (inner.left < inner.right && inner.top < inner.bottom).then_some(inner)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Size {
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PixelAspectRatio(NonZeroU32);

impl PixelAspectRatio {
    pub const SQUARE: Self = Self(SQUARE_PIXEL_ASPECT_RATIO_E4);

    #[must_use]
    pub const fn scaled_by_ten_thousand(self) -> u32 {
        self.0.get()
    }

    #[must_use]
    pub const fn as_fraction(self) -> (NonZeroU32, NonZeroU32) {
        (self.0, SQUARE_PIXEL_ASPECT_RATIO_E4)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Theme {
    Automatic,
    Light,
    Dark,
    Unknown(i32),
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CornerRadii {
    pub top_left: u32,
    pub top_right: u32,
    pub bottom_left: u32,
    pub bottom_right: u32,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Display {
    pub display_id: u32,
    pub frame: Size,
    pub frames_per_second: NonZeroU32,
    pub density: u32,
    pub margins: Insets,
    pub content_insets: Insets,
    pub stable_insets: Option<Insets>,
    pub shown: Rect,
    pub content: Rect,
    pub pixel_aspect_ratio: PixelAspectRatio,
    pub theme: Option<Theme>,
    pub cutout: Option<Rect>,
    pub corner_radii: Option<CornerRadii>,
    pub receiver_elements: Vec<Rect>,
}

impl Display {
    pub(crate) fn from_configuration(
        display_id: u32,
        configuration: &VideoConfiguration,
    ) -> Option<Self> {
        let frame = wire::frame_of(configuration.resolution)?;
        let frames_per_second = wire::frames_per_second_of(configuration.frame_rate)?;
        let ui = configuration.ui_config.as_ref();
        let margins = match ui {
            Some(ui) => insets(ui.margins.as_ref())?,
            None => centered(configuration.margin_width, configuration.margin_height),
        };
        let content_insets = insets(ui.and_then(|ui| ui.content_insets.as_ref()))?;
        let bounds = Rect {
            left: 0,
            top: 0,
            right: frame.width,
            bottom: frame.height,
        };
        let shown = bounds.inset(margins)?;
        let content = shown.inset(content_insets)?;
        let pixel_aspect_ratio = match configuration.pixel_aspect_ratio_e4 {
            Some(value) => PixelAspectRatio(NonZeroU32::new(value)?),
            None => PixelAspectRatio::SQUARE,
        };
        let blended = ui.and_then(|ui| ui.blended_ui.as_ref());
        Some(Self {
            display_id,
            frame,
            frames_per_second,
            density: configuration.density,
            margins,
            content_insets,
            stable_insets: ui
                .and_then(|ui| ui.stable_content_insets.as_ref())
                .and_then(|value| insets(Some(value))),
            shown,
            content,
            pixel_aspect_ratio,
            theme: ui.and_then(|ui| ui.theme).map(theme),
            cutout: ui
                .into_iter()
                .flat_map(|ui| &ui.cutouts)
                .find_map(|cutout| rect(cutout.bounds.as_ref())),
            corner_radii: blended
                .and_then(|ui| ui.corner_radii.as_ref())
                .and_then(corner_radii),
            receiver_elements: blended
                .into_iter()
                .flat_map(|ui| &ui.native_elements)
                .filter_map(|element| rect(element.bounds.as_ref()))
                .collect(),
        })
    }
}

fn centered(width: u32, height: u32) -> Insets {
    Insets {
        top: height - height / 2,
        bottom: height / 2,
        left: width / 2,
        right: width - width / 2,
    }
}

fn pixels(value: Option<u32>) -> Option<u32> {
    let value = value.unwrap_or_default();
    i32::try_from(value).ok().map(|_| value)
}

fn insets(value: Option<&wire::Insets>) -> Option<Insets> {
    match value {
        Some(value) => Some(Insets {
            top: pixels(value.top)?,
            bottom: pixels(value.bottom)?,
            left: pixels(value.left)?,
            right: pixels(value.right)?,
        }),
        None => Some(Insets::default()),
    }
}

fn rect(value: Option<&wire::Insets>) -> Option<Rect> {
    value.and_then(|value| {
        Some(Rect {
            left: pixels(value.left)?,
            top: pixels(value.top)?,
            right: pixels(value.right)?,
            bottom: pixels(value.bottom)?,
        })
    })
}

fn corner_radii(value: &wire::CornerRadii) -> Option<CornerRadii> {
    Some(CornerRadii {
        top_left: pixels(value.top_left)?,
        top_right: pixels(value.top_right)?,
        bottom_left: pixels(value.bottom_left)?,
        bottom_right: pixels(value.bottom_right)?,
    })
}

const fn theme(value: i32) -> Theme {
    match value {
        0 => Theme::Automatic,
        1 => Theme::Light,
        2 => Theme::Dark,
        value => Theme::Unknown(value),
    }
}
