// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

mod content;
mod frame;
mod place;
#[cfg(test)]
mod tests;

use lavashell_core::prelude::{
    Align, Axis, ColorStop, Deferred, Dp, Gradient, GradientKind, Material, Modifier, NodeRef,
    Point, Rect, Size, Ui,
};
use librehup_screens_theme::{PartThemes, VehicleTheme};

pub use content::{CardContent, CardContents, FixedCardContent, ShownContent, WindowContents};
pub use frame::{
    CardFrame, CardFrames, FixedFrame, HomeRoom, SMALLEST_CARD, fixed_frame, frame_cards,
};
pub use place::{CardPlace, PassengerSide};

const CARD_CORNERS: Dp = Dp::new(24.0);

pub fn compose_backdrop(ui: &mut Ui, theme: &VehicleTheme) {
    let colors = theme.colors;
    let whole = Modifier::new().fill_max_width().fill_max_height();
    ui.canvas(Size::new(Dp::ZERO, Dp::ZERO), whole, move |drawing| {
        let size = drawing.size();
        let diagonal = GradientKind::Linear {
            from: Point::default(),
            to: Point::new(size.width, size.height),
        };
        let stops = [
            ColorStop::new(0.0, colors.backdrop_start),
            ColorStop::new(1.0, colors.backdrop_end),
        ];
        drawing.fill(Rect::from_size(size), Gradient::new(diagonal, stops));
    });
}

pub fn compose_card_frames(
    ui: &mut Ui,
    themes: &PartThemes,
    frames: &CardFrames,
    place: CardPlace,
    along_driver_side: Align,
) {
    let spacing = themes.vehicle.spacing;
    let column = (Modifier::new().fill_max_width().fill_max_height())
        .clip(Dp::ZERO)
        .padding(spacing.page)
        .gap(spacing.gap)
        .align_items(along_driver_side);
    let cards: Vec<_> = frames
        .iter()
        .map(|(card, frame)| {
            let (node, width) = frame.preferred_width().map_or_else(
                || {
                    let node = NodeRef::new();
                    let width = node.natural_width();
                    (Some(node), width)
                },
                |width| (None, Deferred::from(width)),
            );
            (card, frame, node, width)
        })
        .collect();
    let shared_width: Option<Deferred<Dp>> = if place.axis() == Axis::Vertical {
        cards
            .iter()
            .map(|(_, _, _, width)| width.clone())
            .reduce(|widest, width| widest.zip(&width).map(|(a, b)| a.max(b)))
    } else {
        None
    };
    ui.layout(place.axis(), column, |ui| {
        for (card, frame, node, width) in cards {
            let theme = frame.look().theme(themes).clone();
            let material = theme
                .elevation()
                .floating(Material::new(theme.colors.surface));
            let mut surface = Modifier::new().tag(card.to_string());
            if let Some(node) = &node {
                surface = surface.node_ref(node);
            }
            if matches!(frame, CardFrame::AsLargeAsContent(_)) {
                let card_width = shared_width.clone().unwrap_or(width);
                surface = surface.width(card_width);
            }
            let surface = surface.material(material, CARD_CORNERS).clip(CARD_CORNERS);
            let frame = frame.clone();
            ui.scoped(card.clone(), surface, move |ui| match &frame {
                CardFrame::AsLargeAsContent(content) => {
                    let container = Modifier::new()
                        .min_size(SMALLEST_CARD.width, SMALLEST_CARD.height)
                        .fill_max_width()
                        .align_items(Align::Center);
                    ui.layout(Axis::Horizontal, container, |ui| {
                        if let Some(content) = content {
                            content.compose(ui, &theme);
                        }
                    });
                }
                CardFrame::Fixed { frame, content } => {
                    let hosted = Modifier::new()
                        .size(frame.size.width, frame.size.height)
                        .align_items(Align::Center);
                    ui.layout(Axis::Horizontal, hosted, |ui| {
                        content.compose(ui, &theme, frame);
                    });
                }
            });
        }
    });
}
