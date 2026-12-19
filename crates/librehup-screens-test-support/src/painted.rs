// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::{
    Affine, Brush, Color, Corners, Dp, DrawCommand, Icon, Point, Polygon, Radius, Rect,
    RoundedRect, Segment, Shape, UnionMember,
};
use lavashell_core::shape::Hollow;

const ROUNDING: f64 = 1e-6;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OutlineOnScreen {
    pub rect: Rect,
    pub corners: Corners<Radius>,
}

impl OutlineOnScreen {
    fn mapped_upright(affine: Affine, local: RoundedRect) -> Self {
        let Rect {
            x,
            y,
            width,
            height,
        } = local.rect;
        let origin = affine.map_point(Point::new(x, y));
        let corners: Corners<Radius> = local.corners.into();
        Self {
            rect: Rect::new(origin.x, origin.y, width * affine.xx, height * affine.yy),
            corners: corners.map(|radius| Radius::new(radius.x * affine.xx, radius.y * affine.yy)),
        }
    }

    #[must_use]
    pub fn lines_up_with(&self, other: &Self) -> bool {
        let edges = |rect: Rect| [rect.x, rect.y, rect.width, rect.height];
        let radii = |corners: Corners<Radius>| {
            (corners.to_array().into_iter()).flat_map(|radius| [radius.x, radius.y])
        };
        let close = |(one, other): (Dp, Dp)| nearly_equal(one, other);
        (edges(self.rect).into_iter().zip(edges(other.rect))).all(close)
            && radii(self.corners).zip(radii(other.corners)).all(close)
    }

    #[must_use]
    pub fn is_shrunk_about_the_centre_of(&self, other: &Self) -> bool {
        let (centre, other_centre) = (self.rect.center(), other.rect.center());
        nearly_equal(centre.x, other_centre.x)
            && nearly_equal(centre.y, other_centre.y)
            && self.rect.width < other.rect.width
            && self.rect.height < other.rect.height
    }

    fn encloses(&self, inner: &Self) -> bool {
        crate::encloses(self.rect, inner.rect)
    }
}

#[must_use]
pub fn nearly_equal(one: Dp, other: Dp) -> bool {
    (one - other).get().abs() < ROUNDING
}

#[must_use]
pub fn rects_nearly_equal(one: Rect, other: Rect) -> bool {
    nearly_equal(one.x, other.x)
        && nearly_equal(one.y, other.y)
        && nearly_equal(one.width, other.width)
        && nearly_equal(one.height, other.height)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PaintedFill {
    pub color: Color,
    pub outline: OutlineOnScreen,
}

impl PaintedFill {
    #[must_use]
    pub fn is_opaque(&self) -> bool {
        self.color.alpha() >= 1.0
    }

    #[must_use]
    pub fn has_the_hue_of(&self, ink: Color) -> bool {
        let opaque = |color: Color| color.with_alpha(1.0).to_argb8();
        opaque(self.color) == opaque(ink)
    }
}

#[derive(Clone, Copy)]
struct Clip {
    inverse: Affine,
    local: RoundedRect,
    outline: OutlineOnScreen,
}

#[derive(Clone)]
struct Canvas {
    affine: Affine,
    opacity: f64,
    clips: Vec<Clip>,
}

impl Canvas {
    fn covers(&self, shape: &Shape, at: Point) -> bool {
        shape_contains(shape, inverse(self.affine).map_point(at))
            && (self.clips.iter()).all(|clip| clip.local.contains(clip.inverse.map_point(at)))
    }

    fn clipped_outline(&self, shape: &Shape) -> OutlineOnScreen {
        let local = match shape {
            Shape::Rounded(rounded) => *rounded,
            Shape::Contour(_) | Shape::Union(_) | Shape::Hollow(_) => {
                RoundedRect::new(shape.bounds(), Corners::default())
            }
        };
        let unclipped = OutlineOnScreen::mapped_upright(self.affine, local);
        (self.clips.iter()).fold(unclipped, |outline, clip| {
            if outline.encloses(&clip.outline) {
                clip.outline
            } else {
                outline
            }
        })
    }

    fn fill_at(&self, shape: &Shape, color: Color, at: Point) -> Option<PaintedFill> {
        self.covers(shape, at).then(|| PaintedFill {
            color: color.with_alpha(color.alpha() * self.opacity),
            outline: self.clipped_outline(shape),
        })
    }

    fn map_rect(&self, local: Rect) -> Rect {
        let corners = [
            Point::new(local.x, local.y),
            Point::new(local.x + local.width, local.y),
            Point::new(local.x, local.y + local.height),
            Point::new(local.x + local.width, local.y + local.height),
        ];
        Rect::bounding(corners.map(|corner| self.affine.map_point(corner))).unwrap_or_default()
    }
}

fn visit_commands(commands: &[DrawCommand], mut visit: impl FnMut(usize, &Canvas, &DrawCommand)) {
    let mut canvas = Canvas {
        affine: Affine::IDENTITY,
        opacity: 1.0,
        clips: Vec::new(),
    };
    let mut saved = Vec::new();
    for (index, command) in commands.iter().enumerate() {
        match command {
            DrawCommand::Save | DrawCommand::EffectLayer { .. } => saved.push(canvas.clone()),
            DrawCommand::Opacity(alpha) | DrawCommand::OpacityLayer { alpha, .. } => {
                saved.push(canvas.clone());
                canvas.opacity *= alpha;
            }
            DrawCommand::Restore => canvas = saved.pop().unwrap_or(canvas),
            DrawCommand::Transform(affine) => canvas.affine = canvas.affine.then(*affine),
            DrawCommand::Clip { rect, corners } => {
                let local = RoundedRect::new(*rect, corners.map(|radius| radius.x));
                canvas.clips.push(Clip {
                    inverse: inverse(canvas.affine),
                    local,
                    outline: OutlineOnScreen::mapped_upright(canvas.affine, local),
                });
            }
            other => visit(index, &canvas, other),
        }
    }
}

pub(crate) fn fills_at(commands: &[DrawCommand], at: Point) -> Vec<PaintedFill> {
    let mut fills = Vec::new();
    visit_commands(commands, |_, canvas, command| match command {
        DrawCommand::Fill {
            shape,
            brush: Brush::Solid(color),
        } => fills.extend(canvas.fill_at(shape, *color, at)),
        DrawCommand::Circle {
            center,
            radius,
            brush: Brush::Solid(color),
        } => {
            let side = *radius * 2.0;
            let square = Rect::new(center.x - *radius, center.y - *radius, side, side);
            fills.extend(canvas.fill_at(&Shape::rounded(square, *radius), *color, at));
        }
        _ => {}
    });
    fills
}

pub(crate) fn path_bounds_inside(commands: &[DrawCommand], container: Rect) -> Option<Rect> {
    let mut bounds: Option<Rect> = None;
    visit_commands(commands, |_, canvas, command| {
        if let DrawCommand::Path {
            start, segments, ..
        } = command
        {
            let points = std::iter::once(*start)
                .chain(segments.iter().copied().flat_map(Segment::points))
                .map(|point| canvas.affine.map_point(point));
            if let Some(path_rect) = Rect::bounding(points)
                && crate::encloses(container, path_rect)
            {
                bounds = Some(match bounds {
                    Some(existing) => existing.union(path_rect),
                    None => path_rect,
                });
            }
        }
    });
    bounds
}

pub(crate) fn texts_inside(commands: &[DrawCommand], container: Rect) -> Vec<(String, Rect)> {
    let mut texts = Vec::new();
    visit_commands(commands, |_, canvas, command| {
        if let DrawCommand::Text { text, rect, .. } = command {
            let mapped = canvas.map_rect(*rect);
            if crate::encloses(container, mapped) {
                texts.push((text.clone(), mapped));
            }
        }
    });
    texts
}

pub(crate) fn text_bounds_inside(
    commands: &[DrawCommand],
    expected: &str,
    container: Rect,
) -> Option<Rect> {
    texts_inside(commands, container)
        .into_iter()
        .find_map(|(text, rect)| (text == expected).then_some(rect))
}

pub(crate) fn fill_bounds_inside(commands: &[DrawCommand], container: Rect) -> Vec<Rect> {
    fills_inside(commands, container)
        .into_iter()
        .map(|fill| fill.outline.rect)
        .collect()
}

pub(crate) fn fills_inside(commands: &[DrawCommand], container: Rect) -> Vec<PaintedFill> {
    let mut fills = Vec::new();
    visit_commands(commands, |_, canvas, command| {
        if let DrawCommand::Fill {
            shape,
            brush: Brush::Solid(color),
        } = command
        {
            let outline = canvas.clipped_outline(shape);
            if crate::encloses(container, outline.rect) {
                fills.push(PaintedFill {
                    color: color.with_alpha(color.alpha() * canvas.opacity),
                    outline,
                });
            }
        }
    });
    fills
}

#[must_use]
pub fn icon_outlines(icon: &Icon) -> Vec<(Point, Vec<Segment>)> {
    (icon.paths.iter())
        .map(|path| (path.start, path.segments.to_vec()))
        .collect()
}

#[must_use]
pub fn drawn_icon_paths(commands: &[DrawCommand], icon: &Icon) -> Vec<(Point, Vec<Segment>)> {
    let outline = icon_outlines(icon);
    (commands.iter())
        .filter_map(|command| match command {
            DrawCommand::Path {
                start, segments, ..
            } => Some((*start, segments.to_vec())),
            _ => None,
        })
        .filter(|path| outline.contains(path))
        .collect()
}

#[must_use]
pub fn icon_path_indices(commands: &[DrawCommand], icon: &Icon) -> Vec<usize> {
    let outline = icon_outlines(icon);
    let mut indices = Vec::new();
    visit_commands(commands, |index, _, command| {
        if let DrawCommand::Path {
            start, segments, ..
        } = command
            && outline.contains(&(*start, segments.to_vec()))
        {
            indices.push(index);
        }
    });
    indices
}

#[must_use]
pub fn stroke_index_around(
    commands: &[DrawCommand],
    target: Rect,
    expected: Color,
) -> Option<usize> {
    let mut found = None;
    visit_commands(commands, |index, canvas, command| {
        if found.is_none()
            && let DrawCommand::Stroke { shape, stroke } = command
            && matches!(stroke.brush, Brush::Solid(color) if color == expected)
            && rects_nearly_equal(canvas.map_rect(shape.bounds()), target)
        {
            found = Some(index);
        }
    });
    found
}

#[must_use]
pub fn fill_index_around(commands: &[DrawCommand], target: Rect, expected: Color) -> Option<usize> {
    let mut found = None;
    visit_commands(commands, |index, canvas, command| {
        if found.is_none()
            && let DrawCommand::Fill {
                shape,
                brush: Brush::Solid(color),
            } = command
            && *color == expected
            && rects_nearly_equal(canvas.clipped_outline(shape).rect, target)
        {
            found = Some(index);
        }
    });
    found
}

#[must_use]
pub fn has_stroke_around(commands: &[DrawCommand], target: Rect, expected: Color) -> bool {
    stroke_index_around(commands, target, expected).is_some()
}

fn shape_contains(shape: &Shape, at: Point) -> bool {
    match shape {
        Shape::Rounded(rounded) => rounded.contains(at),
        Shape::Contour(polygon) => polygon_contains(polygon, at),
        Shape::Hollow(hollow) => hollow_contains(hollow, at),
        Shape::Union(union) => (union.members().iter()).any(|member| match member {
            UnionMember::Rounded(rounded) => rounded.contains(at),
            UnionMember::Contour(polygon) => polygon_contains(polygon, at),
            UnionMember::Hollow(hollow) => hollow_contains(hollow, at),
        }),
    }
}

fn hollow_contains(hollow: &Hollow, at: Point) -> bool {
    hollow.outer().contains(at) && !hollow.hole().contains(at)
}

fn polygon_contains(polygon: &Polygon, at: Point) -> bool {
    let points = polygon.points();
    let edges = points.iter().zip(points.iter().cycle().skip(1));
    let crossed = edges.filter(|(from, to)| {
        (from.y > at.y) != (to.y > at.y)
            && at.x < from.x + (to.x - from.x) * ((at.y - from.y) / (to.y - from.y))
    });
    crossed.count() % 2 == 1
}

fn inverse(affine: Affine) -> Affine {
    let Affine { xx, xy, yx, yy, .. } = affine;
    let determinant = xx * yy - xy * yx;
    let linear = Affine {
        xx: yy / determinant,
        xy: -xy / determinant,
        yx: -yx / determinant,
        yy: xx / determinant,
        translation: Point::default(),
    };
    let moved = linear.map_point(affine.translation);
    linear.translated(Point::new(-moved.x, -moved.y))
}
