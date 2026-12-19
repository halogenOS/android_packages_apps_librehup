// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::{
    Color, ColorStop, Dp, Drawing, FontRoles, Gradient, GradientKind, Point, Rect, TextAlignment,
};
use librehup_screens_theme::TypeStyle;

const MIDDLE_ABOVE_BASELINE: f64 = 0.35;
const CENTRED_LINE: Dp = Dp::new(400.0);

fn color_stops(stops: &[(f64, Color)]) -> Vec<ColorStop> {
    (stops.iter())
        .map(|&(at, color)| ColorStop::new(at, color))
        .collect()
}

pub(super) fn linear(from: Point, to: Point, stops: &[(f64, Color)]) -> Gradient {
    Gradient::new(GradientKind::Linear { from, to }, color_stops(stops))
}

pub(super) fn vertical(from: Dp, to: Dp, stops: &[(f64, Color)]) -> Gradient {
    linear(Point::new(Dp::ZERO, from), Point::new(Dp::ZERO, to), stops)
}

pub(super) fn radial(center: Point, radius: Dp, stops: &[(f64, Color)]) -> Gradient {
    Gradient::new(GradientKind::Radial { center, radius }, color_stops(stops))
}

pub(super) fn sweep(stops: &[(f64, Color)]) -> Gradient {
    let kind = GradientKind::Sweep {
        center: Point::new(Dp::ZERO, Dp::ZERO),
        start: 0.0,
        end: 360.0,
    };
    Gradient::new(kind, color_stops(stops))
}

pub(super) fn square(center: Point, radius: Dp) -> Rect {
    Rect::new(
        center.x - radius,
        center.y - radius,
        radius * 2.0,
        radius * 2.0,
    )
}

pub(super) fn draw_centred_text(
    drawing: &mut Drawing<'_>,
    text: &str,
    baseline: Point,
    (style, color): (TypeStyle, Color),
    fonts: &FontRoles,
) {
    let size = Dp::new(style.size.get());
    let middle = baseline.y - size * MIDDLE_ABOVE_BASELINE;
    let line = Rect::new(
        baseline.x - CENTRED_LINE / 2.0,
        middle - size,
        CENTRED_LINE,
        size * 2.0,
    );
    let mut text_style = style.style(color, fonts);
    text_style.alignment = TextAlignment::Center;
    text_style.max_lines = Some(1);
    drawing.text(text, line, text_style);
}
