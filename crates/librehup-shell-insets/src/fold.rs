// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::{Dp, Insets, Point, Rect};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Layer {
    Home,
    Cards,
    Apps,
    Chrome,
    Keyboard,
    Vehicle,
}

impl Layer {
    const fn rank_from_bottom(self) -> u8 {
        match self {
            Self::Home => 0,
            Self::Cards => 1,
            Self::Apps => 2,
            Self::Chrome => 3,
            Self::Keyboard => 4,
            Self::Vehicle => 5,
        }
    }

    const fn lies_above(self, other: Self) -> bool {
        self.rank_from_bottom() > other.rank_from_bottom()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Edge {
    Top,
    Right,
    Bottom,
    Left,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Shape {
    AlongEdge(Edge),
    Cutout,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Covering {
    pub layer: Layer,
    pub shape: Shape,
    pub now: Option<Rect>,
    pub at_most: Option<Rect>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct WindowInsets {
    pub visible: Insets,
    pub stable: Insets,
    pub cutouts: Vec<Rect>,
    pub stable_cutouts: Vec<Rect>,
}

#[derive(Clone, Copy)]
enum Fold {
    Visible,
    Stable,
}

impl Fold {
    const fn of(self, covering: &Covering) -> Option<Rect> {
        match self {
            Self::Visible => covering.now,
            Self::Stable => covering.at_most,
        }
    }
}

#[must_use]
pub fn window_insets(window: Rect, layer: Layer, coverings: &[Covering]) -> WindowInsets {
    let above: Vec<&Covering> = (coverings.iter())
        .filter(|covering| covering.layer.lies_above(layer))
        .collect();
    WindowInsets {
        visible: edges(window, &above, Fold::Visible),
        stable: edges(window, &above, Fold::Stable),
        cutouts: cutouts(window, &above, Fold::Visible),
        stable_cutouts: cutouts(window, &above, Fold::Stable),
    }
}

fn edges(window: Rect, above: &[&Covering], fold: Fold) -> Insets {
    let deepest = |edge: Edge| {
        (above.iter())
            .filter(|covering| covering.shape == Shape::AlongEdge(edge))
            .filter_map(|covering| fold.of(covering))
            .filter_map(|covered| window.intersection(covered))
            .map(|over| depth(window, edge, over))
            .fold(Dp::ZERO, Dp::max)
    };
    Insets {
        top: deepest(Edge::Top),
        right: deepest(Edge::Right),
        bottom: deepest(Edge::Bottom),
        left: deepest(Edge::Left),
    }
}

fn depth(window: Rect, edge: Edge, over: Rect) -> Dp {
    match edge {
        Edge::Top => over.y + over.height - window.y,
        Edge::Right => window.x + window.width - over.x,
        Edge::Bottom => window.y + window.height - over.y,
        Edge::Left => over.x + over.width - window.x,
    }
}

fn cutouts(window: Rect, above: &[&Covering], fold: Fold) -> Vec<Rect> {
    let from_window = Point::new(Dp::ZERO - window.x, Dp::ZERO - window.y);
    (above.iter())
        .filter(|covering| covering.shape == Shape::Cutout)
        .filter_map(|covering| fold.of(covering))
        .filter_map(|covered| window.intersection(covered))
        .map(|over| over.translated(from_window))
        .collect()
}
