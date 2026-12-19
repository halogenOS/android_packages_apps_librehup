// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::{Affine, Dp, Drawing, Point};
use num_traits::ToPrimitive;

const ARC_STEP_DEGREES: f64 = 3.0;

pub(crate) fn polar(center: Point, radius: Dp, degrees: f64) -> Point {
    beside(center, degrees, (radius, Dp::ZERO))
}

pub(crate) fn beside(at: Point, degrees: f64, (along, across): (Dp, Dp)) -> Point {
    let (sin, cos) = degrees.to_radians().sin_cos();
    at.offset(along * cos - across * sin, along * sin + across * cos)
}

pub(crate) fn arc(center: Point, radius: Dp, from: f64, to: f64) -> Vec<Point> {
    let steps = ((to - from).abs() / ARC_STEP_DEGREES).ceil().max(1.0);
    steps.to_u32().map_or_else(Vec::new, |steps| {
        let along = |step: u32| from + (to - from) * f64::from(step) / f64::from(steps);
        (0..=steps)
            .map(|step| polar(center, radius, along(step)))
            .collect()
    })
}

pub(crate) fn paint_turned(
    drawing: &mut Drawing<'_>,
    center: Point,
    degrees: f64,
    paint: impl FnOnce(&mut Drawing<'_>),
) {
    let turn = Affine::translate(center).then(Affine::rotate(degrees.to_radians()));
    drawing.transformed(turn, paint);
}
