// SPDX-License-Identifier: GPL-3.0-only
use std::rc::Rc;

use lavashell_core::numbers::whole_count;
use lavashell_core::prelude::{Density, Dp, Insets, PixelSize, Px, Rect, Size};
use librehup_screens_theme::{PartLook, Spacing};
use librehup_shell_model::{CardId, Shell};

use crate::{CardContent, CardContents, FixedCardContent, ShownContent};

pub const SMALLEST_CARD: Size = Size::new(Dp::new(240.0), Dp::new(96.0));

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HomeRoom {
    pub size: Size,
    pub density: Density,
}

#[derive(Clone)]
pub enum CardFrame {
    AsLargeAsContent(Option<Rc<dyn CardContent>>),
    Fixed {
        frame: FixedFrame,
        content: Rc<dyn FixedCardContent>,
    },
}

impl CardFrame {
    #[must_use]
    pub fn look(&self) -> PartLook {
        match self {
            Self::AsLargeAsContent(Some(content)) => content.look(),
            Self::AsLargeAsContent(None) | Self::Fixed { .. } => PartLook::Vehicle,
        }
    }

    #[must_use]
    pub fn preferred_width(&self) -> Option<Dp> {
        match self {
            Self::Fixed { frame, .. } => Some(frame.size.width),
            Self::AsLargeAsContent(Some(content)) => content
                .preferred_width()
                .map(|width| width.max(SMALLEST_CARD.width)),
            Self::AsLargeAsContent(None) => None,
        }
    }
}

impl PartialEq for CardFrame {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::AsLargeAsContent(content), Self::AsLargeAsContent(other)) => {
                content.as_ref().map(address) == other.as_ref().map(address)
            }
            (
                Self::Fixed { frame, content },
                Self::Fixed {
                    frame: other_frame,
                    content: other_content,
                },
            ) => frame == other_frame && address(content) == address(other_content),
            _ => false,
        }
    }
}

fn address<T: ?Sized>(content: &Rc<T>) -> *const () {
    Rc::as_ptr(content).cast()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FixedFrame {
    pub size: Size,
    pub pixels: PixelSize,
}

#[derive(Clone, Default, PartialEq)]
pub struct CardFrames(Vec<(CardId, CardFrame)>);

impl CardFrames {
    pub fn iter(&self) -> impl Iterator<Item = (&CardId, &CardFrame)> {
        self.0.iter().map(|(card, frame)| (card, frame))
    }

    pub fn fixed(&self) -> impl Iterator<Item = (&CardId, &FixedFrame)> {
        self.iter().filter_map(|(card, frame)| match frame {
            CardFrame::Fixed { frame, .. } => Some((card, frame)),
            CardFrame::AsLargeAsContent(_) => None,
        })
    }
}

#[must_use]
pub fn fixed_frame(size: Size, density: Density) -> Option<FixedFrame> {
    let (width, frame_width) = even_pixels(size.width, density)?;
    let (height, frame_height) = even_pixels(size.height, density)?;
    Some(FixedFrame {
        size: Size::new(frame_width, frame_height),
        pixels: PixelSize::new(width, height),
    })
}

#[must_use]
pub fn frame_cards(
    shell: &Shell,
    contents: &CardContents,
    room: HomeRoom,
    spacing: &Spacing,
) -> CardFrames {
    let inner = Rect::from_size(room.size).inset(Insets::all(spacing.page));
    let fitted = |requested: Dp, smallest: Dp, largest: Dp| requested.max(smallest).min(largest);
    let fix = |requested: Size| {
        let width = fitted(requested.width, SMALLEST_CARD.width, inner.width);
        let height = fitted(requested.height, SMALLEST_CARD.height, inner.height);
        fixed_frame(Size::new(width, height), room.density)
    };
    let frames = (shell.visible_cards())
        .filter_map(|card| {
            let frame = match contents.get(card) {
                None => CardFrame::AsLargeAsContent(None),
                Some(ShownContent::AsLargeAsContent(content)) => {
                    CardFrame::AsLargeAsContent(Some(Rc::clone(content)))
                }
                Some(ShownContent::Fixed { requested, content }) => CardFrame::Fixed {
                    frame: fix(requested.unwrap_or(SMALLEST_CARD))?,
                    content: Rc::clone(content),
                },
            };
            Some((card.clone(), frame))
        })
        .collect();
    CardFrames(frames)
}

fn even_pixels(length: Dp, density: Density) -> Option<(u32, Dp)> {
    let pairs = (density.to_px(length).get() / 2.0).floor();
    let pixels = u32::try_from(whole_count(pairs * 2.0).ok()?).ok()?;
    (pixels > 0).then(|| (pixels, density.to_dp(Px::new(f64::from(pixels)))))
}
