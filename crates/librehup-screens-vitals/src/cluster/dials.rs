// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::constant;
use lavashell_core::prelude::{
    Color, Dp, Drawing, FontRole, FontWeight, NonNegativeDp, Point, Rect,
};
use librehup_screens_theme::TypeStyle;
use librehup_vitals_app::{Figure, ShownVitals, SpeedUnit};

use super::DialStyle;
use super::motion::SpeedAnimated;
use super::paint::{draw_centred_text, radial, square, sweep};
use super::palette::{CruiseTones, Palette, Turn};
use crate::polar::{arc, beside, paint_turned, polar};

pub(super) const RADIUS: Dp = Dp::new(136.0);
pub(super) const BACKDROP_REACH: Dp = Dp::new(RADIUS.get() + 54.0);
pub(super) const START: f64 = 150.0;
pub(super) const SWEEP: f64 = 240.0;
const TIP_GLOW_REACH: Dp = Dp::new(70.0);
const PAINT_MARGIN: Dp = Dp::new(2.0);

const SPEED_FIGURE: TypeStyle = TypeStyle::new(FontRole::Display, 80.0, FontWeight::SEMI_BOLD);
const SCALE_NUMBER: TypeStyle = TypeStyle::new(FontRole::Label, 13.0, FontWeight::MEDIUM);

pub(super) const LIT_FROM: f64 = 0.3;
const TRAIL_SHOWN_FROM: f64 = 0.4;
const BUG_SHOWN_FROM: f64 = 0.02;
const BUG_GLOWS_FROM: f64 = 0.05;
pub(super) const OUTSIDE_SCALE: Dp = Dp::new(5.0);
const GPS_MARK_LENGTH: Dp = Dp::new(6.5);
const GPS_MARK_HALF_WIDTH: Dp = Dp::new(3.75);
const PAGE_NEEDLE: Blade = Blade {
    inner: Dp::new(RADIUS.get() - 24.0),
    core: Dp::new(RADIUS.get() - 12.0),
    outer: Dp::new(RADIUS.get() + 9.0),
    glow: constant!(NonNegativeDp::try_new(Dp::new(6.0))),
};
const LIT_LINE: Dp = Dp::new(2.5);
const BUG_GLOW_RADIUS: Dp = Dp::new(22.0);

pub(super) const MAJOR_STEP: u16 = 20;

#[derive(Clone, Copy, Debug)]
pub(super) struct Blade {
    pub inner: Dp,
    pub core: Dp,
    pub outer: Dp,
    pub glow: NonNegativeDp,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Tick {
    pub outer: Dp,
    pub length: Dp,
    pub width: Dp,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct LitArc {
    pub center: Point,
    pub radius: Dp,
    pub end: f64,
    pub width: Dp,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct DialTones {
    backdrop: Color,
    pub rim: Color,
    tick: Color,
    pub major_tick: Color,
    pub faint: Color,
    pub disc_top: Color,
    pub disc_bottom: Color,
}

impl DialTones {
    pub(super) fn of(turn: Turn) -> Self {
        Self {
            backdrop: turn.tone(0x0f_13_14),
            rim: turn.tone(0x2a_34_36),
            tick: turn.tone(0x4a_56_59),
            major_tick: turn.tone(0x7a_86_8a),
            faint: turn.tone(0x8b_96_9b),
            disc_top: turn.tone(0x24_2e_2e),
            disc_bottom: turn.tone(0x1a_21_21),
        }
    }
}

pub(super) const fn scale_top(unit: SpeedUnit) -> u16 {
    match unit {
        SpeedUnit::KilometersPerHour => 240,
        SpeedUnit::MilesPerHour => 160,
    }
}

pub(super) fn angle(top: u16, speed: f64) -> f64 {
    let top = f64::from(top);
    START + SWEEP * speed.clamp(0.0, top) / top
}

pub(super) fn closeness(speed: f64, needle: f64, width: f64) -> f64 {
    (-((speed - needle) / width).powi(2)).exp()
}

pub(super) fn bug_outline(at: Point, degrees: f64, scale: f64) -> Vec<Point> {
    let corners = [
        (0.0, -6.5),
        (0.0, -2.2),
        (3.2, 0.0),
        (0.0, 2.2),
        (0.0, 6.5),
        (9.0, 6.5),
        (9.0, -6.5),
    ];
    (corners.into_iter())
        .map(|(along, across)| {
            let offset = (Dp::new(along * scale), Dp::new(across * scale));
            beside(at, degrees, offset)
        })
        .collect()
}

pub(super) fn gps_caret(tip: Point, degrees: f64, scale: f64) -> [Point; 3] {
    let corner = |across: Dp| beside(tip, degrees, (GPS_MARK_LENGTH * scale, across * scale));
    [
        tip,
        corner(GPS_MARK_HALF_WIDTH),
        corner(Dp::ZERO - GPS_MARK_HALF_WIDTH),
    ]
}

pub(super) fn paint_cruise_mark(drawing: &mut Drawing<'_>, tones: CruiseTones) {
    let at = Point::new(Dp::new(7.0), Dp::new(9.0));
    paint_cruise_bug(drawing, tones, &bug_outline(at, -90.0, 0.85), Dp::new(1.2));
}

pub(super) fn paint_cruise_bug(
    drawing: &mut Drawing<'_>,
    tones: CruiseTones,
    outline: &[Point],
    rim: Dp,
) {
    drawing.path(outline, true, tones.fill, None);
    drawing.path(outline, true, tones.rim, Some(rim));
}

pub(super) fn paint_backdrop(drawing: &mut Drawing<'_>, palette: &Palette, center: Point) {
    let dark = palette.dials.backdrop;
    let stops = [
        (0.0, dark.with_alpha(0.97)),
        (0.74, dark.with_alpha(0.93)),
        (1.0, dark.with_alpha(0.0)),
    ];
    drawing.circle(
        center,
        BACKDROP_REACH,
        radial(center, BACKDROP_REACH, &stops),
    );
    let ring = arc(center, RADIUS + Dp::new(20.0), 0.0, 360.0);
    let faint = palette.ink.with_alpha(0.0046);
    drawing.path(&ring, true, faint, Some(Dp::new(1.0)));
}

pub(super) struct SpeedDial {
    speed: Option<Figure<SpeedUnit>>,
    top: u16,
    gps: bool,
    cruise: bool,
}

impl SpeedDial {
    pub(super) fn of(shown: &ShownVitals, unit: SpeedUnit) -> Option<Self> {
        shown.shows_speed_dial().then(|| Self {
            speed: shown.speed.map(|speed| speed.figure),
            top: scale_top(unit),
            gps: shown.gps_speed.is_some(),
            cruise: shown.cruise.is_some(),
        })
    }

    fn angle(&self, speed: f64) -> f64 {
        angle(self.top, speed)
    }

    pub(super) fn paint(
        &self,
        drawing: &mut Drawing<'_>,
        center: Point,
        style: &DialStyle<'_>,
        animated: &SpeedAnimated,
    ) {
        let palette = style.palette;
        paint_backdrop(drawing, palette, center);
        if self.speed.is_some() {
            self.paint_tip_glow(drawing, center, palette.accent, animated);
        }
        paint_face(drawing, center, palette);
        if self.speed.is_some() {
            self.paint_trail(drawing, center, palette.accent, animated);
            if animated.needle > LIT_FROM {
                let lit = LitArc {
                    center,
                    radius: RADIUS,
                    end: self.angle(animated.needle),
                    width: LIT_LINE,
                };
                paint_lit_arc(drawing, palette.accent, lit);
            }
        }
        let needle = self.speed.map(|_| animated.needle);
        self.paint_scale(drawing, center, style, needle);
        if self.gps {
            self.paint_gps_mark(drawing, center, palette.muted, animated.gps_mark);
        }
        if self.cruise && animated.bug_scale >= BUG_SHOWN_FROM {
            self.paint_bug(drawing, center, palette, animated);
        }
        if let Some(speed) = self.speed {
            let degrees = self.angle(animated.needle);
            paint_needle(drawing, palette, center, degrees, PAGE_NEEDLE);
            let words = (style.label, palette.muted);
            let at = |down: f64| center.offset(Dp::ZERO, Dp::new(down));
            draw_centred_text(
                drawing,
                style.text.words.speed,
                at(-60.0),
                words,
                style.fonts,
            );
            let figure = (SPEED_FIGURE, palette.ink);
            draw_centred_text(
                drawing,
                &speed.value.to_string(),
                at(26.0),
                figure,
                style.fonts,
            );
            let unit = style.text.unit(speed.unit);
            draw_centred_text(drawing, unit, at(56.0), words, style.fonts);
        }
    }

    fn paint_tip_glow(
        &self,
        drawing: &mut Drawing<'_>,
        center: Point,
        accent: Color,
        animated: &SpeedAnimated,
    ) {
        let tip = polar(center, RADIUS, self.angle(animated.needle));
        let half = f64::from(self.top) / 2.0;
        let rate = (animated.needle_rate.abs() / 12.0).min(1.0);
        let strength = 0.0111 + 0.0287 * rate + 0.0123 * animated.needle / half;
        let stops = [
            (0.0, accent.with_alpha(strength)),
            (1.0, accent.with_alpha(0.0)),
        ];
        drawing.fill(
            square(tip, TIP_GLOW_REACH),
            radial(tip, TIP_GLOW_REACH, &stops),
        );
    }

    fn paint_trail(
        &self,
        drawing: &mut Drawing<'_>,
        center: Point,
        accent: Color,
        animated: &SpeedAnimated,
    ) {
        let (needle, from) = (animated.needle, animated.trail);
        let travel = (needle - from).abs();
        if travel < TRAIL_SHOWN_FROM {
            return;
        }
        let (start, end) = (self.angle(from.min(needle)), self.angle(from.max(needle)));
        let reach = (end - start) / 360.0;
        let head = accent.with_alpha(0.3093 * (travel / 4.0).min(1.0));
        let (low, high) = if needle > from {
            (accent.with_alpha(0.0), head)
        } else {
            (head, accent.with_alpha(0.0))
        };
        let origin = Point::new(Dp::ZERO, Dp::ZERO);
        paint_turned(drawing, center, start, |drawing| {
            let mut wedge = arc(origin, RADIUS, 0.0, end - start);
            wedge.extend(arc(origin, RADIUS - Dp::new(24.0), end - start, 0.0));
            let stops = [
                (0.0, low),
                (reach, high),
                ((reach + 0.001).min(1.0), accent.with_alpha(0.0)),
            ];
            drawing.path(&wedge, true, sweep(&stops), None);
        });
    }

    fn paint_scale(
        &self,
        drawing: &mut Drawing<'_>,
        center: Point,
        style: &DialStyle<'_>,
        needle: Option<f64>,
    ) {
        let palette = style.palette;
        let (ink, muted, tones) = (palette.ink, palette.muted, &palette.dials);
        let near = |speed: f64, width| needle.map_or(0.0, |needle| closeness(speed, needle, width));
        for step in 0..=self.top {
            let speed = f64::from(step);
            let close = near(speed, 9.0);
            let tick = if step % MAJOR_STEP == 0 {
                Some((15.0, 1.7, tones.major_tick.mix(ink, close)))
            } else if step % 10 == 0 {
                Some((10.0, 1.4, tones.tick.mix(ink, close).with_alpha(0.8093)))
            } else if step % 5 == 0 {
                Some((7.0, 1.1, tones.tick.mix(muted, close).with_alpha(0.5637)))
            } else {
                (close >= 0.04).then(|| (4.0 + 2.0 * close, 1.0, muted.with_alpha(0.7221 * close)))
            };
            if let Some((length, width, color)) = tick {
                let tick = Tick {
                    outer: RADIUS - Dp::new(3.0),
                    length: Dp::new(length),
                    width: Dp::new(width),
                };
                paint_tick(drawing, center, self.angle(speed), tick, color);
            }
        }
        for step in (0..=self.top).step_by(MAJOR_STEP.into()) {
            let speed = f64::from(step);
            let at = polar(center, RADIUS - Dp::new(38.0), self.angle(speed));
            let color = tones.faint.mix(ink, near(speed, 14.0));
            let baseline = at.offset(Dp::ZERO, Dp::new(4.5));
            let number = (SCALE_NUMBER, color);
            draw_centred_text(drawing, &step.to_string(), baseline, number, style.fonts);
        }
    }

    fn paint_gps_mark(
        &self,
        drawing: &mut Drawing<'_>,
        center: Point,
        muted: Color,
        gps_mark: f64,
    ) {
        let degrees = self.angle(gps_mark);
        let tip = polar(center, RADIUS + OUTSIDE_SCALE, degrees);
        let caret = gps_caret(tip, degrees, 1.0);
        drawing.path(&caret, true, muted, None);
    }

    fn paint_bug(
        &self,
        drawing: &mut Drawing<'_>,
        center: Point,
        palette: &Palette,
        animated: &SpeedAnimated,
    ) {
        let degrees = self.angle(animated.bug);
        let at = polar(center, RADIUS + OUTSIDE_SCALE, degrees);
        let (lit, scale) = (animated.bug_lit, animated.bug_scale);
        let outline = bug_outline(at, degrees, scale);
        if lit > BUG_GLOWS_FROM {
            let glow_center = beside(at, degrees, (Dp::new(4.5 * scale), Dp::ZERO));
            let reach = BUG_GLOW_RADIUS * scale;
            let stops = [
                (0.0, palette.accent.with_alpha(0.45 * lit)),
                (0.45, palette.accent.with_alpha(0.16 * lit)),
                (1.0, palette.accent.with_alpha(0.0)),
            ];
            drawing.circle(glow_center, reach, radial(glow_center, reach, &stops));
            drawing.path(&outline, true, palette.accent.with_alpha(lit), None);
        }
        let rim = palette.muted.mix(palette.accent, lit);
        drawing.path(&outline, true, rim, Some(Dp::new(1.3)));
    }
}

fn paint_face(drawing: &mut Drawing<'_>, center: Point, palette: &Palette) {
    let ink = palette.ink;
    let reach = RADIUS + Dp::new(4.0);
    let inner = 0.35 * (RADIUS / reach);
    let face = [
        (inner, ink.with_alpha(0.0)),
        (inner + 0.82 * (1.0 - inner), ink.with_alpha(0.0014)),
        (1.0, ink.with_alpha(0.0046)),
    ];
    let mut wedge = vec![center];
    wedge.extend(arc(center, RADIUS, START, START + SWEEP));
    drawing.path(&wedge, true, radial(center, reach, &face), None);
    let inner_ring = arc(
        center,
        RADIUS - Dp::new(50.0),
        START + 4.0,
        START + SWEEP - 4.0,
    );
    drawing.path(
        &inner_ring,
        false,
        ink.with_alpha(0.0072),
        Some(Dp::new(1.0)),
    );
    let rim = arc(center, RADIUS, START, START + SWEEP);
    drawing.path(&rim, false, palette.dials.rim, Some(Dp::new(1.5)));
}

pub(super) fn paint_lit_arc(drawing: &mut Drawing<'_>, accent: Color, lit: LitArc) {
    let LitArc {
        center,
        radius,
        end,
        width,
    } = lit;
    let travel = end - START;
    let reach = travel / 360.0;
    let tail = (reach + 0.001).min(1.0);
    let line = arc(Point::new(Dp::ZERO, Dp::ZERO), radius, 0.0, travel);
    paint_turned(drawing, center, START, |drawing| {
        for (extra_width, gain) in [
            (11.0, 0.07),
            (7.5, 0.13),
            (4.5, 0.22),
            (2.2, 0.34),
            (0.0, 1.0),
        ] {
            let stops = [
                (0.0, accent.with_alpha(0.0604 * gain)),
                (reach, accent.with_alpha(gain)),
                (tail, accent.with_alpha(0.0)),
            ];
            drawing.path(
                &line,
                false,
                sweep(&stops),
                Some(width + Dp::new(extra_width)),
            );
        }
    });
}

pub(super) fn paint_needle(
    drawing: &mut Drawing<'_>,
    palette: &Palette,
    center: Point,
    degrees: f64,
    blade: Blade,
) {
    let at = |along: Dp, across: Dp| beside(center, degrees, (along, across));
    let shape = |spread: Dp| {
        let along = spread * 0.85;
        [
            at(blade.inner - along * 0.5, Dp::new(-0.5) - spread * 0.6),
            at(blade.outer + along, Dp::new(-1.7) - spread),
            at(blade.outer + along, Dp::new(1.7) + spread),
            at(blade.inner - along * 0.5, Dp::new(0.5) + spread * 0.6),
        ]
    };
    let glow = blade.glow.get();
    for (scale, alpha) in [(1.0, 0.07), (0.68, 0.13), (0.42, 0.22), (0.20, 0.36)] {
        drawing.path(
            &shape(glow * scale),
            true,
            palette.accent.with_alpha(alpha),
            None,
        );
    }
    drawing.path(&shape(Dp::ZERO), true, palette.accent, None);
    let core = [
        at(blade.core, Dp::new(-0.6)),
        at(blade.outer, Dp::new(-1.1)),
        at(blade.outer, Dp::new(1.1)),
        at(blade.core, Dp::new(0.6)),
    ];
    drawing.path(&core, true, palette.ink, None);
}

pub(super) fn paint_tick(
    drawing: &mut Drawing<'_>,
    center: Point,
    degrees: f64,
    tick: Tick,
    color: Color,
) {
    let inner = polar(center, tick.outer - tick.length, degrees);
    drawing.line(inner, polar(center, tick.outer, degrees), tick.width, color);
}

pub(super) fn dial_square(center: Point) -> Rect {
    square(center, RADIUS)
}

pub(super) fn speed_paint_bounds(center: Point) -> Rect {
    square(center, RADIUS + TIP_GLOW_REACH + PAINT_MARGIN)
}
