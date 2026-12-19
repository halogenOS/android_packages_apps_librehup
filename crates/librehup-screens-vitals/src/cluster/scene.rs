// SPDX-License-Identifier: GPL-3.0-only
use std::iter::{once, successors};

use lavashell_core::prelude::{Affine, Color, Dp, Drawing, Point, Rect};

use super::SceneFrame;
use super::layout::Layout;
use super::paint::{linear, radial, vertical};
use super::palette::Turn;
use super::vehicle::paint_vehicle;

const FOCAL: f64 = 400.0;
const CAMERA_HEIGHT: f64 = 3.2;
pub(super) const VEHICLE_Z: f64 = 7.4;
pub(super) const NEAR: f64 = 5.5;
const FAR: f64 = 260.0;
const BRIGHTEST: f64 = 30.6;
const ROAD_LIGHT_SHOWN_FROM: f64 = 0.001;
const STRAIGHT_BEND: f64 = 1e-6;
const HILL_STEP: Dp = Dp::new(12.0);
const SIDE_FADE: Dp = Dp::new(120.0);
const BOTTOM_FADE: Dp = Dp::new(296.0);

#[derive(Clone, Copy, Debug)]
pub(super) struct SceneTones {
    amber: Color,
    air: Color,
    haze: Color,
    near_hills: Color,
    far_hills: Color,
    soil: [Color; 3],
    asphalt: [Color; 3],
}

impl SceneTones {
    pub(super) fn of(turn: Turn) -> Self {
        let tone = |hex| turn.tone(hex);
        Self {
            amber: Color::rgb(0xff_b0_40),
            air: tone(0x10_18_1b),
            haze: tone(0x14_32_3f),
            near_hills: tone(0x0f_22_2a),
            far_hills: tone(0x0b_17_1b),
            soil: [0x0d_1a_1f, 0x0c_13_16_u32, 0x0f_14_16_u32].map(tone),
            asphalt: [0x13_2a_33, 0x14_1d_20, 0x1a_22_24].map(tone),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Camera {
    x: Dp,
    horizon: Dp,
    bend: f64,
}

impl Camera {
    pub(super) fn straight_for(layout: &Layout) -> Self {
        Self {
            x: layout.middle(),
            horizon: layout.horizon(),
            bend: 0.0,
        }
    }

    pub(super) fn project(&self, x: f64, y: f64, z: f64) -> Point {
        let ahead = (z - (VEHICLE_Z + 2.0)).max(0.0);
        let bent = 0.5 * self.bend * ahead * ahead;
        Point::new(
            self.x + Dp::new(FOCAL * (x + bent) / z),
            self.horizon + Dp::new(FOCAL * (CAMERA_HEIGHT - y) / z),
        )
    }

    pub(super) fn strip_steps(&self, curved: u16) -> u16 {
        if self.bend.abs() < STRAIGHT_BEND {
            2
        } else {
            curved
        }
    }

    fn screen_row(&self, z: f64) -> Dp {
        self.horizon + Dp::new(FOCAL * CAMERA_HEIGHT / z)
    }

    pub(super) fn strip(
        &self,
        (left, right): (f64, f64),
        (near, far): (f64, f64),
        steps: u16,
    ) -> Vec<Point> {
        let depths = depths(near.max(NEAR * 0.9), far.min(FAR), steps);
        let along = depths.iter().map(|&z| self.project(left, 0.0, z));
        let back = depths.iter().rev().map(|&z| self.project(right, 0.0, z));
        along.chain(back).collect()
    }
}

fn depths(near: f64, far: f64, steps: u16) -> Vec<f64> {
    let steps = steps.max(2);
    let last = f64::from(steps - 1);
    (0..steps)
        .map(|step| near * (far / near).powf(f64::from(step) / last))
        .collect()
}

fn clearness(z: f64) -> f64 {
    (1.0 - (z - 30.0) / 170.0).clamp(0.0, 1.0)
}

fn repeating(from: f64, period: f64, flow: f64, to: f64) -> impl Iterator<Item = f64> {
    let passed = flow.rem_euclid(period);
    successors(Some(from - passed), move |z| Some(z + period)).take_while(move |&z| z < to)
}

fn ridge(x: f64, seed: f64) -> f64 {
    let wave = |frequency: f64, phase: f64| (x * frequency + seed * phase).sin();
    let broad = 0.5 + 0.5 * wave(0.0071, 1.0);
    3.0 + 13.0 * broad * broad + 7.0 * (0.5 + 0.5 * wave(0.019, 2.1)) + 2.5 * wave(0.051, 3.7)
}

pub(super) fn paint_scene(drawing: &mut Drawing<'_>, frame: &SceneFrame<'_>) {
    let (layout, animated) = (frame.layout, frame.animated);
    let camera = Camera {
        bend: animated.bend,
        ..Camera::straight_for(layout)
    };
    paint_sky(drawing, frame);
    paint_soil_grid(drawing, frame, &camera);
    paint_asphalt(drawing, frame, &camera);
    if animated.road_light > ROAD_LIGHT_SHOWN_FROM {
        paint_road_light(drawing, frame, &camera);
    }
    paint_edges(drawing, frame, &camera);
    paint_dashes(drawing, frame, &camera);
    paint_posts(drawing, frame, &camera);
    paint_haze(drawing, frame);
    paint_vehicle(drawing, frame);
    paint_finish(drawing, frame);
}

fn paint_sky(drawing: &mut Drawing<'_>, frame: &SceneFrame<'_>) {
    let (layout, backdrop, palette) = (frame.layout, frame.backdrop, frame.palette);
    let (horizon, accent, tones) = (layout.horizon(), palette.accent, &palette.scene);
    let (left, right, width) = (backdrop.left, backdrop.right(), backdrop.width);
    let air = [(0.0, palette.page), (0.5, tones.air), (1.0, tones.haze)];
    let sky = Rect::new(left, Dp::ZERO, width, horizon + Dp::new(1.0));
    drawing.fill(sky, vertical(layout.top, horizon, &air));
    paint_glow(drawing, frame);
    let shift = -frame.animated.heading.to_radians() * FOCAL;
    let hills = [
        (1.3, tones.near_hills, 0.0799, 0.85),
        (4.2, tones.far_hills, 0.0234, 0.55),
    ];
    let (from, to) = (left - Dp::new(10.0), right + Dp::new(10.0));
    for (seed, fill, rim, scale) in hills {
        let xs = successors(Some(from), |&x| Some(x + HILL_STEP)).take_while(|&x| x < to);
        let line: Vec<Point> = xs
            .chain(once(to))
            .map(|x| Point::new(x, horizon - Dp::new(ridge(x.get() - shift, seed) * scale)))
            .collect();
        let mut outline = line.clone();
        let below = horizon + Dp::new(1.0);
        outline.extend([Point::new(to, below), Point::new(from, below)]);
        drawing.path(&outline, true, fill, None);
        let edge = [
            (0.0, accent.with_alpha(0.0)),
            (0.5, accent.with_alpha(rim)),
            (1.0, accent.with_alpha(0.0)),
        ];
        let across = linear(
            Point::new(left, Dp::ZERO),
            Point::new(right, Dp::ZERO),
            &edge,
        );
        drawing.path(&line, false, across, Some(Dp::new(1.0)));
    }
    let [top, upper, bottom] = tones.soil;
    let soil = [(0.0, top), (0.25, upper), (1.0, bottom)];
    let soil_rect = Rect::new(left, horizon, width, layout.height - horizon);
    drawing.fill(soil_rect, vertical(horizon, layout.bottom(), &soil));
}

fn paint_glow(drawing: &mut Drawing<'_>, frame: &SceneFrame<'_>) {
    let (layout, accent, animated) = (frame.layout, frame.palette.accent, frame.animated);
    let speed = (animated.meters_per_second / BRIGHTEST).clamp(0.0, 1.0);
    let strength = 0.6 + 0.4 * speed + 0.09 * animated.breath;
    let over_horizon = Point::new(layout.middle(), layout.horizon());
    let flattened = Affine::translate(over_horizon).then(Affine::scale(1.0, 0.4));
    drawing.transformed(flattened, |drawing| {
        let stops = [
            (0.0, accent.with_alpha(0.1275 * strength)),
            (0.3, accent.with_alpha(0.0207 * strength)),
            (1.0, accent.with_alpha(0.0)),
        ];
        let reach = Dp::new(480.0);
        let half_width = Dp::new(540.0);
        let rect = Rect::new(-half_width, -reach, half_width * 2.0, reach);
        let origin = Point::new(Dp::ZERO, Dp::ZERO);
        drawing.fill(rect, radial(origin, reach, &stops));
    });
}

fn paint_soil_grid(drawing: &mut Drawing<'_>, frame: &SceneFrame<'_>, camera: &Camera) {
    let (layout, accent, flow) = (frame.layout, frame.palette.accent, frame.animated.flow);
    let rails = [
        (0.0, accent.with_alpha(0.0)),
        (0.3, accent.with_alpha(0.0111)),
        (1.0, accent.with_alpha(0.018)),
    ];
    let rail = vertical(layout.horizon(), layout.bottom(), &rails);
    let depths = depths(NEAR, 180.0, camera.strip_steps(18));
    for across in [9.0, 13.5, 20.0, 29.0, 42.0] {
        for x in [-across, across] {
            let points: Vec<Point> = (depths.iter())
                .map(|&z| camera.project(x, 0.0, z))
                .collect();
            drawing.path(&points, false, rail.clone(), Some(Dp::new(1.0)));
        }
    }
    for z in repeating(NEAR + 10.0, 10.0, flow, 170.0) {
        let color = accent.with_alpha(0.0155 * clearness(z) * ((z - NEAR) / 2.0).clamp(0.0, 1.0));
        for (from, to) in [(-6.2, -46.0), (6.2, 46.0)] {
            let (start, end) = (camera.project(from, 0.0, z), camera.project(to, 0.0, z));
            drawing.line(start, end, Dp::new(1.0), color);
        }
    }
}

fn paint_asphalt(drawing: &mut Drawing<'_>, frame: &SceneFrame<'_>, camera: &Camera) {
    let (layout, palette) = (frame.layout, frame.palette);
    let [top, upper, bottom] = palette.scene.asphalt;
    let tones = [(0.0, top), (0.12, upper), (1.0, bottom)];
    let road = camera.strip((-5.9, 5.9), (NEAR, FAR), camera.strip_steps(32));
    let down = vertical(layout.horizon(), layout.bottom(), &tones);
    drawing.path(&road, true, down, None);
    let (near, far, ink) = (VEHICLE_Z + 4.2, 60.0, palette.ink);
    let stops = [(0.0, ink.with_alpha(0.0)), (1.0, ink.with_alpha(0.0111))];
    let lamp = vertical(camera.screen_row(far), camera.screen_row(near), &stops);
    let lit = camera.strip((-1.0, 1.0), (near, far), camera.strip_steps(14));
    drawing.path(&lit, true, lamp, None);
}

fn paint_road_light(drawing: &mut Drawing<'_>, frame: &SceneFrame<'_>, camera: &Camera) {
    let (accent, animated) = (frame.palette.accent, frame.animated);
    let (lit, flow) = (animated.road_light, animated.flow);
    let (near, full, far) = (VEHICLE_Z + 9.0, VEHICLE_Z + 17.0, VEHICLE_Z + 62.0);
    let (top, bottom) = (camera.screen_row(far), camera.screen_row(near));
    let peak = (camera.screen_row(full) - top) / (bottom - top);
    let light = [
        (0.0, accent.with_alpha(0.0)),
        (peak, accent.with_alpha(0.0516 * lit)),
        (1.0, accent.with_alpha(0.0)),
    ];
    let lit_road = camera.strip((-1.7, 1.7), (near, far), camera.strip_steps(18));
    drawing.path(&lit_road, true, vertical(top, bottom, &light), None);
    for z in repeating(near + 6.0, 6.0, flow, far) {
        let fade = lit * ((z - near) / 7.0).clamp(0.0, 1.0) * ((far - z) / 25.0).clamp(0.0, 1.0);
        let chevron = [
            (-1.35, z),
            (0.0, z + 1.5),
            (1.35, z),
            (1.35, z + 0.6),
            (0.0, z + 2.1),
            (-1.35, z + 0.6),
        ];
        let points: Vec<Point> = (chevron.iter())
            .map(|&(x, z)| camera.project(x, 0.0, z))
            .collect();
        drawing.path(&points, true, accent.with_alpha(0.389 * fade), None);
    }
}

fn paint_edges(drawing: &mut Drawing<'_>, frame: &SceneFrame<'_>, camera: &Camera) {
    let (layout, palette) = (frame.layout, frame.palette);
    let (horizon, bottom) = (layout.horizon(), layout.bottom());
    let (ink, accent) = (palette.ink, palette.accent);
    let steps = camera.strip_steps(32);
    for (half_width, gain) in [(1.05, 0.08), (0.70, 0.16), (0.44, 0.26), (0.24, 0.38)] {
        let halo = [
            (0.0, accent.with_alpha(0.0)),
            (0.15, accent.with_alpha(0.1342 * gain)),
            (1.0, accent.with_alpha(0.3093 * gain)),
        ];
        let brush = vertical(horizon, bottom, &halo);
        for x in [-5.55, 5.55] {
            let strip = camera.strip((x - half_width, x + half_width), (NEAR, FAR), steps);
            drawing.path(&strip, true, brush.clone(), None);
        }
    }
    let line = [
        (0.0, ink.with_alpha(0.0)),
        (0.1, ink.with_alpha(0.0747)),
        (0.6, ink.with_alpha(0.4924)),
        (1.0, ink.with_alpha(0.7221)),
    ];
    let brush = vertical(horizon, bottom, &line);
    for x in [-5.55, 5.55] {
        let strip = camera.strip((x - 0.08, x + 0.08), (NEAR, FAR), steps);
        drawing.path(&strip, true, brush.clone(), None);
    }
}

fn paint_dashes(drawing: &mut Drawing<'_>, frame: &SceneFrame<'_>, camera: &Camera) {
    let (ink, flow) = (frame.palette.ink, frame.animated.flow);
    let (period, dash) = (12.0, 4.5);
    for x in [-1.85, 1.85] {
        let starts = repeating(NEAR - period, period, flow, FAR);
        for z in starts.filter(|z| z + dash >= NEAR) {
            let alpha = 0.389 * clearness(z) * (0.45 + 0.55 * ((z - 6.0) / 8.0).clamp(0.0, 1.0));
            let strip = camera.strip((x - 0.06, x + 0.06), (z, z + dash), 2);
            drawing.path(&strip, true, ink.with_alpha(alpha), None);
        }
    }
}

fn paint_posts(drawing: &mut Drawing<'_>, frame: &SceneFrame<'_>, camera: &Camera) {
    let (palette, flow) = (frame.palette, frame.animated.flow);
    let posts = repeating(NEAR + 40.0, 40.0, flow, 200.0).filter(|&z| z >= 9.0);
    for z in posts {
        for (x, reflector) in [(-7.3, palette.scene.amber), (7.3, palette.ink)] {
            let (base, top) = (camera.project(x, 0.0, z), camera.project(x, 1.0, z));
            let width = Dp::new((FOCAL * 0.11 / z).max(0.6));
            let alpha = clearness(z) * ((z - 9.0) / 12.0).clamp(0.0, 1.0);
            let tall = base.y - top.y;
            let left = base.x - width / 2.0;
            let post = palette.ink.with_alpha(0.0907 * alpha);
            drawing.fill(Rect::new(left, top.y, width, tall), post);
            let light_top = top.y + tall * 0.1;
            let light = Rect::new(left, light_top, width, (tall * 0.14).max(Dp::new(0.8)));
            drawing.fill(light, reflector.with_alpha(0.8093 * alpha));
        }
    }
}

fn paint_haze(drawing: &mut Drawing<'_>, frame: &SceneFrame<'_>) {
    let (horizon, backdrop) = (frame.layout.horizon(), frame.backdrop);
    let haze = frame.palette.scene.haze;
    let (top, bottom) = (horizon - Dp::new(2.0), horizon + Dp::new(24.0));
    let down = vertical(top, bottom, &[(0.0, haze), (1.0, haze.with_alpha(0.0))]);
    drawing.fill(
        Rect::new(backdrop.left, top, backdrop.width, bottom - top),
        down,
    );
}

fn paint_finish(drawing: &mut Drawing<'_>, frame: &SceneFrame<'_>) {
    let (layout, backdrop, page) = (frame.layout, frame.backdrop, frame.palette.page);
    let (left, right, width) = (backdrop.left, backdrop.right(), backdrop.width);
    let bottom = layout.bottom();
    let side = [(0.0, page.with_alpha(0.85)), (1.0, page.with_alpha(0.0))];
    let at = |x: Dp| Point::new(x, Dp::ZERO);
    let left_fade = linear(at(left), at(left + SIDE_FADE), &side);
    drawing.fill(Rect::new(left, Dp::ZERO, SIDE_FADE, bottom), left_fade);
    let right_fade = linear(at(right), at(right - SIDE_FADE), &side);
    drawing.fill(
        Rect::new(right - SIDE_FADE, Dp::ZERO, SIDE_FADE, bottom),
        right_fade,
    );
    let fade = layout.top + BOTTOM_FADE;
    let stops = [(0.0, page.with_alpha(0.0)), (1.0, page)];
    let under = vertical(fade, bottom - Dp::new(4.0), &stops);
    drawing.fill(
        Rect::new(left, fade, width, bottom - fade + Dp::new(2.0)),
        under,
    );
    let below = bottom + Dp::new(1.0);
    drawing.fill(Rect::new(left, below, width, layout.height - bottom), page);
}
