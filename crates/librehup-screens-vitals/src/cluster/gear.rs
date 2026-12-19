// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::{
    Color, ColorStop, Dp, Drawing, FontRole, FontRoles, FontWeight, Gradient, GradientKind, Icon,
    IconStyle, Point, Rect,
};
use librehup_screens_theme::TypeStyle;
use librehup_vitals_app::Indicator;

use super::paint::{draw_centred_text, radial, square};
use super::palette::Palette;
use crate::copy::VitalsText;
use crate::polar::arc;

pub(super) const GEAR_RADIUS: Dp = Dp::new(38.0);
const RIM_WIDTH: Dp = Dp::new(1.5);
const PAINT_MARGIN: Dp = Dp::new(2.0);
const GEAR_MARK: TypeStyle = TypeStyle::new(FontRole::Display, 56.0, FontWeight::SEMI_BOLD);
const LIGHT_RADIUS: Dp = Dp::new(20.4);
const LIGHT_GLOW_RADIUS: Dp = Dp::new(LIGHT_RADIUS.get() * 1.45);
const FLASH_SHOWN_FROM: f64 = 0.01;

pub(super) fn gear_square(center: Point) -> Rect {
    square(center, GEAR_RADIUS)
}

pub(super) fn gear_paint_bounds(center: Point) -> Rect {
    square(center, GEAR_RADIUS + RIM_WIDTH + PAINT_MARGIN)
}

pub(super) fn paint_gear_disc(
    drawing: &mut Drawing<'_>,
    palette: &Palette,
    fonts: &FontRoles,
    center: Point,
    flash: f64,
    (indicator, text): (Indicator, &VitalsText),
    brake_light: &Icon,
) {
    let kind = GradientKind::Conical {
        start: center.offset(Dp::ZERO, Dp::new(-14.0)),
        start_radius: Dp::new(4.0),
        end: center,
        end_radius: GEAR_RADIUS,
    };
    let stops = vec![
        ColorStop::new(0.0, palette.dials.disc_top.with_alpha(0.96)),
        ColorStop::new(1.0, palette.dials.disc_bottom.with_alpha(0.96)),
    ];
    drawing.circle(center, GEAR_RADIUS, Gradient::new(kind, stops));
    let rim = if flash > FLASH_SHOWN_FROM {
        palette.accent.with_alpha(0.0328 + 0.6893 * flash)
    } else {
        palette.ink.with_alpha(0.009)
    };
    let ring = arc(center, GEAR_RADIUS - Dp::new(0.5), 0.0, 360.0);
    drawing.path(&ring, true, rim, Some(RIM_WIDTH));
    let inside = GEAR_RADIUS - Dp::new(2.0);
    let disc = square(center, inside);
    drawing.save();
    drawing.clip(disc, inside);
    match indicator {
        Indicator::Gear(gear) => {
            let baseline = center.offset(Dp::ZERO, Dp::new(20.0));
            let mark = (GEAR_MARK, palette.ink);
            draw_centred_text(drawing, &text.gear_mark(gear), baseline, mark, fonts);
        }
        Indicator::ParkingBrake => {
            let glow = [
                (0.0, palette.danger.with_alpha(0.32)),
                (0.55, palette.danger.with_alpha(0.11)),
                (1.0, palette.danger.with_alpha(0.0)),
            ];
            drawing.circle(
                center,
                LIGHT_GLOW_RADIUS,
                radial(center, LIGHT_GLOW_RADIUS, &glow),
            );
            paint_brake_light(drawing, brake_light, center, palette.danger);
        }
    }
    drawing.restore();
}

fn paint_brake_light(drawing: &mut Drawing<'_>, glyph: &Icon, center: Point, color: Color) {
    let light = square(center, LIGHT_RADIUS);
    drawing.icon(glyph, light, color, IconStyle::Outlined);
}
