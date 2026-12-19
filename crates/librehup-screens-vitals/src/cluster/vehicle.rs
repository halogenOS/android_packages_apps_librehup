// SPDX-License-Identifier: GPL-3.0-only
use std::f64::consts::TAU;

use lavashell_core::prelude::{Affine, Color, Dp, Drawing, Gradient, Point, Rect};

use super::SceneFrame;
use super::paint::{linear, radial};
use super::palette::Turn;
use super::scene::{Camera, NEAR, VEHICLE_Z};

const BRAKE_SHOWN_FROM: f64 = 0.01;
const POOL_SEGMENTS: u16 = 64;
const SHADOW_ALPHAS: [f64; 5] = [0.05, 0.10, 0.17, 0.28, 0.48];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct VehicleTones {
    tail: Color,
    shadow: Color,
    deck: [Color; 2],
    mirror: Color,
    cabin: Color,
    side_window: Color,
    roof: [Color; 2],
    rear_window: [Color; 3],
    rear: [Color; 3],
    plate: Color,
    bumper: Color,
}

impl VehicleTones {
    pub(super) fn of(turn: Turn) -> Self {
        let tone = |hex| turn.tone(hex);
        Self {
            tail: Color::rgb(0xff_46_36),
            shadow: Color::rgb(0x00_00_00),
            deck: [0x33_40_43, 0x3f_4c_50].map(tone),
            mirror: tone(0x3a_47_4a),
            cabin: tone(0x2e_39_3c),
            side_window: tone(0x0d_14_17),
            roof: [0x45_53_5a, 0x5a_6a_71].map(tone),
            rear_window: [0x0b_11_14, 0x15_26_30, 0x0e_17_1c].map(tone),
            rear: [0x12_18_1a, 0x23_2c_2f, 0x36_42_3f].map(tone),
            plate: tone(0x1a_21_23),
            bumper: tone(0x0b_0f_10),
        }
    }
}

type Face = [[f64; 3]; 4];

const Z: f64 = VEHICLE_Z;
const REAR: Face = [
    [-0.93, 0.24, Z],
    [0.93, 0.24, Z],
    [0.92, 0.95, Z + 0.15],
    [-0.92, 0.95, Z + 0.15],
];
const DECK: Face = [
    [-0.92, 0.95, Z + 0.15],
    [0.92, 0.95, Z + 0.15],
    [0.84, 0.86, Z + 4.4],
    [-0.84, 0.86, Z + 4.4],
];
const BACK: Face = [
    [-0.82, 0.98, Z + 0.75],
    [0.82, 0.98, Z + 0.75],
    [0.62, 1.41, Z + 1.6],
    [-0.62, 1.41, Z + 1.6],
];
const ROOF: Face = [
    [-0.62, 1.41, Z + 1.6],
    [0.62, 1.41, Z + 1.6],
    [0.6, 1.43, Z + 2.8],
    [-0.6, 1.43, Z + 2.8],
];
const SIDE_LEFT: Face = [
    [-0.82, 0.98, Z + 0.75],
    [-0.82, 0.98, Z + 3.6],
    [-0.6, 1.43, Z + 2.8],
    [-0.62, 1.41, Z + 1.6],
];
const SIDE_RIGHT: Face = [
    [0.82, 0.98, Z + 3.6],
    [0.82, 0.98, Z + 0.75],
    [0.62, 1.41, Z + 1.6],
    [0.6, 1.43, Z + 2.8],
];
const MIRROR_LEFT: Face = [
    [-1.12, 1.0, Z + 3.25],
    [-0.84, 1.0, Z + 3.25],
    [-0.84, 1.04, Z + 3.6],
    [-1.1, 1.03, Z + 3.6],
];
const MIRROR_RIGHT: Face = [
    [0.84, 1.0, Z + 3.25],
    [1.12, 1.0, Z + 3.25],
    [1.1, 1.03, Z + 3.6],
    [0.84, 1.04, Z + 3.6],
];
const FOOTPRINT: Face = [
    [-1.06, 0.0, Z - 0.2],
    [1.06, 0.0, Z - 0.2],
    [1.0, 0.0, Z + 4.6],
    [-1.0, 0.0, Z + 4.6],
];

#[derive(Clone, Copy, Debug)]
struct Patch {
    radius: f64,
    u: (f64, f64),
    v: (f64, f64),
}

impl Patch {
    const fn new(radius: f64, u: (f64, f64), v: (f64, f64)) -> Self {
        Self { radius, u, v }
    }

    const fn rounded(radius: f64) -> Self {
        Self::new(radius, (0.0, 1.0), (0.0, 1.0))
    }
}

fn mix(from: [f64; 3], to: [f64; 3], share: f64) -> [f64; 3] {
    [0, 1, 2].map(|axis| from[axis] + (to[axis] - from[axis]) * share)
}

fn point_on(face: &Face, u: f64, v: f64) -> [f64; 3] {
    let [low_left, low_right, high_right, high_left] = *face;
    mix(
        mix(low_left, low_right, u),
        mix(high_left, high_right, u),
        v,
    )
}

fn outline(camera: &Camera, face: &Face, patch: Patch) -> Vec<Point> {
    let Patch { radius, u, v } = patch;
    let corners = [
        (u.1 - radius, v.0 + radius, -90.0_f64),
        (u.1 - radius, v.1 - radius, 0.0),
        (u.0 + radius, v.1 - radius, 90.0),
        (u.0 + radius, v.0 + radius, 180.0),
    ];
    let steps = [0.0, 15.0, 30.0, 45.0, 60.0, 75.0, 90.0];
    (corners.into_iter())
        .flat_map(|(across, up, start)| {
            steps.map(|step| {
                let (sin, cos) = (start + step).to_radians().sin_cos();
                let [x, y, z] = point_on(face, across + radius * cos, up + radius * sin);
                camera.project(x, y, z)
            })
        })
        .collect()
}

fn up_face(
    camera: &Camera,
    face: &Face,
    (from, to): (f64, f64),
    stops: &[(f64, Color)],
) -> Gradient {
    let at = |v: f64| {
        let [x, y, z] = point_on(face, 0.5, v);
        camera.project(x, y, z)
    };
    linear(at(from), at(to), stops)
}

fn hull(mut points: Vec<Point>) -> Vec<Point> {
    points.sort_by(|a, b| (a.x.get().total_cmp(&b.x.get())).then(a.y.get().total_cmp(&b.y.get())));
    let cross = |o: Point, a: Point, b: Point| {
        (a.x - o.x).get() * (b.y - o.y).get() - (a.y - o.y).get() * (b.x - o.x).get()
    };
    let half = |points: &mut dyn Iterator<Item = Point>| {
        let mut half: Vec<Point> = Vec::new();
        for point in points {
            while let [.., before, last] = half[..]
                && cross(before, last, point) <= 0.0
            {
                half.truncate(half.len() - 1);
            }
            half.push(point);
        }
        if !half.is_empty() {
            half.truncate(half.len() - 1);
        }
        half
    };
    let mut lower = half(&mut points.iter().copied());
    lower.extend(half(&mut points.iter().rev().copied()));
    lower
}

#[derive(Clone, Copy, Debug)]
struct EllipseScale {
    x: f64,
    y: f64,
}

impl EllipseScale {
    const fn uniform(factor: f64) -> Self {
        Self {
            x: factor,
            y: factor,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Ellipse {
    center: Point,
    across: Dp,
    down: Dp,
}

impl Ellipse {
    fn from_bounds(bounds: Rect) -> Option<Self> {
        let (across, down) = (bounds.width / 2.0, bounds.height / 2.0);
        (across > Dp::ZERO && down > Dp::ZERO).then_some(Self {
            center: bounds.center(),
            across,
            down,
        })
    }

    fn scaled(self, scale: EllipseScale) -> Self {
        Self {
            center: self.center,
            across: self.across * scale.x,
            down: self.down * scale.y,
        }
    }

    fn paint(self, drawing: &mut Drawing<'_>, stops: &[(f64, Color)]) {
        let squash =
            Affine::translate(self.center).then(Affine::scale(1.0, self.down / self.across));
        drawing.transformed(squash, |drawing| {
            let origin = Point::new(Dp::ZERO, Dp::ZERO);
            drawing.circle(origin, self.across, radial(origin, self.across, stops));
        });
    }
}

pub(super) struct VehicleGeometry {
    pool_ring: Vec<Point>,
    pool_fill: Option<Ellipse>,
    brake_wash: Option<Ellipse>,
    shadows: [Vec<Point>; 5],
    deck: Vec<Point>,
    deck_brush: Gradient,
    mirrors: [Vec<Point>; 2],
    cabin: Vec<Point>,
    side_windows: [Vec<Point>; 2],
    roof: Vec<Point>,
    roof_brush: Gradient,
    rear_window: Vec<Point>,
    rear_window_brush: Gradient,
    glint: Vec<Point>,
    third_brake: Vec<Point>,
    rear: Vec<Point>,
    rear_brush: Gradient,
    plate: Vec<Point>,
    bumper: Vec<Point>,
    taillight_bar_glow: Option<Ellipse>,
    taillight_bar: Vec<Point>,
    taillight_corners: [Vec<Point>; 2],
    taillight_glows: [Option<Ellipse>; 2],
}

impl VehicleGeometry {
    pub(super) fn new(camera: &Camera, tones: &VehicleTones) -> Self {
        let pool_ring: Vec<Point> = (0..POOL_SEGMENTS)
            .map(|step| {
                let (sin, cos) = (f64::from(step) / f64::from(POOL_SEGMENTS) * TAU).sin_cos();
                camera.project(2.2 * cos, 0.0, Z + 2.2 + 2.2 * sin)
            })
            .collect();
        let pool_fill = Rect::bounding(pool_ring.iter().copied()).and_then(Ellipse::from_bounds);
        let brake_wash = Rect::bounding(camera.strip((-1.2, 1.2), (NEAR, Z + 0.2), 2))
            .map(|bounds| bounds.outset(Dp::new(14.0)))
            .and_then(Ellipse::from_bounds);
        let shadows = [
            Patch::new(0.26, (-0.15, 1.15), (-0.10, 1.10)),
            Patch::new(0.24, (-0.10, 1.10), (-0.07, 1.07)),
            Patch::new(0.23, (-0.06, 1.06), (-0.04, 1.04)),
            Patch::new(0.21, (-0.03, 1.03), (-0.02, 1.02)),
            Patch::rounded(0.2),
        ]
        .map(|patch| outline(camera, &FOOTPRINT, patch));
        let [deck_low, deck_high] = tones.deck;
        let deck_brush = up_face(
            camera,
            &DECK,
            (0.0, 1.0),
            &[(0.0, deck_low), (1.0, deck_high)],
        );
        let cabin_points = ([BACK, ROOF, SIDE_LEFT, SIDE_RIGHT].iter().flatten())
            .map(|&[x, y, z]| camera.project(x, y, z))
            .collect();
        let window_patch = Patch::new(0.06, (0.1, 0.9), (0.16, 0.8));
        let [roof_low, roof_high] = tones.roof;
        let roof_brush = up_face(
            camera,
            &ROOF,
            (0.0, 1.0),
            &[(0.0, roof_low), (1.0, roof_high)],
        );
        let [glass_low, glass_middle, glass_high] = tones.rear_window;
        let rear_window_brush = up_face(
            camera,
            &BACK,
            (0.0, 1.0),
            &[(0.0, glass_low), (0.6, glass_middle), (1.0, glass_high)],
        );
        let [rear_low, rear_middle, rear_high] = tones.rear;
        let rear_brush = up_face(
            camera,
            &REAR,
            (0.0, 1.0),
            &[(0.0, rear_low), (0.35, rear_middle), (1.0, rear_high)],
        );
        let taillight_corners = [(0.02, 0.2), (0.8, 0.98)]
            .map(|u| outline(camera, &REAR, Patch::new(0.03, u, (0.66, 0.84))));
        let taillight_glows = [
            taillight_glow(&taillight_corners[0], EllipseScale { x: 2.4, y: 3.2 }),
            taillight_glow(&taillight_corners[1], EllipseScale { x: 2.4, y: 3.2 }),
        ];
        let taillight_bar_bloom =
            outline(camera, &REAR, Patch::new(0.03, (0.02, 0.98), (0.64, 0.84)));
        let taillight_bar_glow =
            taillight_glow(&taillight_bar_bloom, EllipseScale { x: 1.35, y: 2.6 });
        Self {
            pool_ring,
            pool_fill,
            brake_wash,
            shadows,
            deck: outline(camera, &DECK, Patch::rounded(0.14)),
            deck_brush,
            mirrors: [MIRROR_LEFT, MIRROR_RIGHT]
                .map(|face| outline(camera, &face, Patch::rounded(0.4))),
            cabin: hull(cabin_points),
            side_windows: [SIDE_LEFT, SIDE_RIGHT].map(|face| outline(camera, &face, window_patch)),
            roof: outline(camera, &ROOF, Patch::new(0.14, (0.03, 0.97), (0.02, 0.98))),
            roof_brush,
            rear_window: outline(camera, &BACK, Patch::new(0.08, (0.08, 0.92), (0.1, 0.9))),
            rear_window_brush,
            glint: outline(camera, &BACK, Patch::new(0.0, (0.18, 0.4), (0.1, 0.9))),
            third_brake: outline(camera, &BACK, Patch::new(0.02, (0.4, 0.6), (0.9, 0.97))),
            rear: outline(camera, &REAR, Patch::rounded(0.1)),
            rear_brush,
            plate: outline(camera, &REAR, Patch::new(0.03, (0.36, 0.64), (0.3, 0.52))),
            bumper: outline(camera, &REAR, Patch::new(0.02, (0.06, 0.94), (0.0, 0.12))),
            taillight_bar_glow,
            taillight_bar: outline(camera, &REAR, Patch::new(0.01, (0.03, 0.97), (0.72, 0.77))),
            taillight_corners,
            taillight_glows,
        }
    }
}

fn taillight_glow(region: &[Point], scale: EllipseScale) -> Option<Ellipse> {
    Rect::bounding(region.iter().copied())
        .and_then(Ellipse::from_bounds)
        .map(|ellipse| ellipse.scaled(scale))
}

pub(super) fn paint_vehicle(drawing: &mut Drawing<'_>, frame: &SceneFrame<'_>) {
    let (palette, brake, vehicle) = (frame.palette, frame.animated.brake, frame.vehicle);
    paint_pool(drawing, frame);
    if brake > BRAKE_SHOWN_FROM
        && let Some(wash) = vehicle.brake_wash
    {
        let tail = palette.vehicle.tail;
        let stops = [
            (0.0, tail.with_alpha(0.14 * brake)),
            (0.55, tail.with_alpha(0.055 * brake)),
            (1.0, tail.with_alpha(0.0)),
        ];
        wash.paint(drawing, &stops);
    }
    for (shadow, alpha) in vehicle.shadows.iter().zip(SHADOW_ALPHAS) {
        drawing.path(shadow, true, palette.vehicle.shadow.with_alpha(alpha), None);
    }
    paint_body(drawing, frame);
    paint_lights(drawing, frame);
    let light = palette.accent.with_alpha(0.0516);
    drawing.path(&vehicle.deck, true, light, Some(Dp::new(1.0)));
}

fn paint_pool(drawing: &mut Drawing<'_>, frame: &SceneFrame<'_>) {
    let (accent, breath, vehicle) = (frame.palette.accent, frame.animated.breath, frame.vehicle);
    let pulse = 0.72 + 0.28 * breath;
    if let Some(fill) = vehicle.pool_fill {
        let stops = [
            (0.0, accent.with_alpha(0.0516 * pulse)),
            (0.75, accent.with_alpha(0.0111 * pulse)),
            (1.0, accent.with_alpha(0.0)),
        ];
        fill.paint(drawing, &stops);
    }
    let halo = 0.1342 * pulse;
    for (width, weight) in [(13.0, 0.06), (9.0, 0.12), (5.8, 0.22), (3.2, 0.34)] {
        drawing.path(
            &vehicle.pool_ring,
            true,
            accent.with_alpha(halo * weight),
            Some(Dp::new(width)),
        );
    }
    drawing.path(
        &vehicle.pool_ring,
        true,
        accent.with_alpha(0.2583 * pulse),
        Some(Dp::new(1.2)),
    );
}

fn paint_body(drawing: &mut Drawing<'_>, frame: &SceneFrame<'_>) {
    let (palette, brake, vehicle) = (frame.palette, frame.animated.brake, frame.vehicle);
    let tones = &palette.vehicle;
    drawing.path(&vehicle.deck, true, vehicle.deck_brush.clone(), None);
    for mirror in &vehicle.mirrors {
        drawing.path(mirror, true, tones.mirror, None);
    }
    drawing.path(&vehicle.cabin, true, tones.cabin, None);
    for side in &vehicle.side_windows {
        drawing.path(side, true, tones.side_window, None);
    }
    drawing.path(&vehicle.roof, true, vehicle.roof_brush.clone(), None);
    drawing.path(
        &vehicle.rear_window,
        true,
        vehicle.rear_window_brush.clone(),
        None,
    );
    drawing.path(
        &vehicle.glint,
        true,
        palette.accent.with_alpha(0.0111),
        None,
    );
    if brake > BRAKE_SHOWN_FROM {
        drawing.path(
            &vehicle.third_brake,
            true,
            tones.tail.with_alpha(0.9019 * brake),
            None,
        );
    }
    drawing.path(&vehicle.rear, true, vehicle.rear_brush.clone(), None);
    drawing.path(&vehicle.plate, true, tones.plate, None);
    drawing.path(&vehicle.bumper, true, tones.bumper, None);
}

fn paint_lights(drawing: &mut Drawing<'_>, frame: &SceneFrame<'_>) {
    let (tail, brake, vehicle) = (
        frame.palette.vehicle.tail,
        frame.animated.brake,
        frame.vehicle,
    );
    let bloom = 0.1342 + 0.5879 * brake;
    let spread = EllipseScale::uniform(1.0 + 0.6 * brake);
    if let Some(bar_glow) = vehicle.taillight_bar_glow {
        let bar_stops = [
            (0.0, tail.with_alpha(bloom * 0.52)),
            (0.45, tail.with_alpha(bloom * 0.22)),
            (1.0, tail.with_alpha(0.0)),
        ];
        bar_glow.scaled(spread).paint(drawing, &bar_stops);
    }
    let glow_stops = [
        (0.0, tail.with_alpha(0.24 + 0.46 * brake)),
        (0.45, tail.with_alpha(0.08 + 0.22 * brake)),
        (1.0, tail.with_alpha(0.0)),
    ];
    for glow in vehicle.taillight_glows.iter().flatten() {
        glow.scaled(spread).paint(drawing, &glow_stops);
    }
    let lit = tail.with_alpha(0.2277 + 0.4944 * brake);
    drawing.path(&vehicle.taillight_bar, true, lit, None);
    let cluster = tail.with_alpha(0.3093 + 0.6907 * brake);
    for corner in &vehicle.taillight_corners {
        drawing.path(corner, true, cluster, None);
    }
}
