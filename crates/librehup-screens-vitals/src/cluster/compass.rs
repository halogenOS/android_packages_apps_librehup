// SPDX-License-Identifier: GPL-3.0-only
use std::iter::successors;

use lavashell_core::prelude::{Dp, Drawing, FontRole, FontWeight, Point, Rect};
use librehup_screens_theme::TypeStyle;
use librehup_vitals_app::{CompassPoint, ShownHeading, ShownVitals};

use super::DialStyle;
use super::dials::{BACKDROP_REACH, RADIUS, START, SWEEP, paint_backdrop};
use super::paint::{draw_centred_text, radial, square};
use crate::polar::{arc, polar};

const HEADING_FIGURE: TypeStyle = TypeStyle::new(FontRole::Display, 64.0, FontWeight::SEMI_BOLD);
const HEADING_POINT: TypeStyle = TypeStyle::new(FontRole::Label, 16.0, FontWeight::MEDIUM);
const CARD_POINT: TypeStyle = TypeStyle::new(FontRole::Label, 15.0, FontWeight::MEDIUM);
const INDEX_GLOW_RADIUS: Dp = Dp::new(26.0);
const PAINT_MARGIN: Dp = Dp::new(2.0);

const INDEX: f64 = 270.0;
const TICK_STEP: f64 = 5.0;
const TICK_FADE: f64 = 18.0;
const POINT_HIDDEN_WITHIN: f64 = 36.0;
const POINT_FADE: f64 = 10.0;

pub(super) fn compass_paint_bounds(center: Point) -> Rect {
    square(center, BACKDROP_REACH + PAINT_MARGIN)
}

pub(super) struct Compass {
    heading: ShownHeading,
}

impl Compass {
    pub(super) fn of(shown: &ShownVitals) -> Option<Self> {
        shown.heading.map(|heading| Self { heading })
    }

    pub(super) fn paint(
        &self,
        drawing: &mut Drawing<'_>,
        center: Point,
        style: &DialStyle<'_>,
        heading: f64,
    ) {
        let palette = style.palette;
        let (ink, muted, accent) = (palette.ink, palette.muted, palette.accent);
        let half = SWEEP / 2.0;
        paint_backdrop(drawing, palette, center);
        let track = arc(center, RADIUS, START, START + SWEEP);
        drawing.path(&track, false, palette.raised, Some(Dp::new(10.0)));
        let first = ((heading - half) / TICK_STEP).ceil() * TICK_STEP;
        let bearings = successors(Some(first), |bearing| Some(bearing + TICK_STEP));
        for bearing in bearings.take_while(|&bearing| bearing <= heading + half) {
            let off = bearing - heading;
            let fade = ((half - off.abs()) / TICK_FADE).clamp(0.0, 1.0);
            let degrees = bearing.rem_euclid(360.0);
            let north = degrees < 0.5;
            let cardinal = degrees % 45.0 < 0.5;
            let (reach, alpha, width) = if cardinal {
                (8.0, 0.6402, 2.0)
            } else if degrees % 15.0 < 0.5 {
                (6.0, 0.2121, 1.4)
            } else {
                (3.0, 0.0604, 1.4)
            };
            let color = if north {
                accent.with_alpha(fade)
            } else {
                ink.with_alpha(alpha * fade)
            };
            let angle = INDEX + off;
            let reach = Dp::new(reach);
            let (inner, outer) = (
                polar(center, RADIUS - reach, angle),
                polar(center, RADIUS + reach, angle),
            );
            drawing.line(inner, outer, Dp::new(width), color);
            let shown = fade * ((off.abs() - POINT_HIDDEN_WITHIN) / POINT_FADE).clamp(0.0, 1.0);
            if cardinal && shown > 0.01 {
                let at = polar(center, RADIUS - Dp::new(25.0), angle);
                let color = if north { accent } else { muted };
                let mark = style.text.compass_point(CompassPoint::of(degrees));
                let baseline = at.offset(Dp::ZERO, Dp::new(5.0));
                draw_centred_text(
                    drawing,
                    mark,
                    baseline,
                    (CARD_POINT, color.with_alpha(shown)),
                    style.fonts,
                );
            }
        }
        self.paint_index(drawing, center, style);
    }

    fn paint_index(&self, drawing: &mut Drawing<'_>, center: Point, style: &DialStyle<'_>) {
        let palette = style.palette;
        let (ink, muted, accent) = (palette.ink, palette.muted, palette.accent);
        let top = center.y - RADIUS;
        let at =
            |across: f64, down: f64| Point::new(center.x + Dp::new(across), top + Dp::new(down));
        let glow_center = Point::new(center.x, top);
        let glow = [
            (0.0, accent.with_alpha(0.48)),
            (0.4, accent.with_alpha(0.18)),
            (1.0, accent.with_alpha(0.0)),
        ];
        drawing.circle(
            glow_center,
            INDEX_GLOW_RADIUS,
            radial(glow_center, INDEX_GLOW_RADIUS, &glow),
        );
        let index = [at(0.0, -9.0), at(-6.0, -19.0), at(6.0, -19.0)];
        drawing.path(&index, true, accent, None);
        drawing.line(at(0.0, -6.0), at(0.0, 7.0), Dp::new(2.5), ink);
        let below = |down: f64| center.offset(Dp::ZERO, Dp::new(down));
        let words = style.text.words;
        draw_centred_text(
            drawing,
            words.heading,
            below(-60.0),
            (style.label, muted),
            style.fonts,
        );
        let degrees = style.text.degrees(self.heading.degrees);
        draw_centred_text(
            drawing,
            &degrees,
            below(22.0),
            (HEADING_FIGURE, ink),
            style.fonts,
        );
        let point = style.text.compass_point(self.heading.point);
        draw_centred_text(
            drawing,
            point,
            below(56.0),
            (HEADING_POINT, muted),
            style.fonts,
        );
    }
}
