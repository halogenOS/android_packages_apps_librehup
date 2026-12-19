// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::PixelSize;
use librehup_shell_insets::{Edge, PixelCutout, PixelInsets, PixelWindowInsets};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct InsetStrips {
    pub left: u32,
    pub top: u32,
    pub right: u32,
    pub bottom: u32,
}

impl InsetStrips {
    #[must_use]
    pub fn clearing(insets: &PixelWindowInsets, size: PixelSize) -> Self {
        let PixelInsets {
            left,
            top,
            right,
            bottom,
        } = insets.visible;
        let visible = Self {
            left,
            top,
            right,
            bottom,
        };
        (insets.cutouts.iter()).fold(visible, |strips, cutout| {
            strips.deepened(Clearance::shallowest(*cutout, size))
        })
    }

    fn deepened(self, clearance: Clearance) -> Self {
        let depth = clearance.depth;
        match clearance.edge {
            Edge::Left => Self {
                left: self.left.max(depth),
                ..self
            },
            Edge::Top => Self {
                top: self.top.max(depth),
                ..self
            },
            Edge::Right => Self {
                right: self.right.max(depth),
                ..self
            },
            Edge::Bottom => Self {
                bottom: self.bottom.max(depth),
                ..self
            },
        }
    }
}

#[derive(Clone, Copy)]
struct Clearance {
    edge: Edge,
    depth: u32,
}

impl Clearance {
    fn shallowest(cutout: PixelCutout, size: PixelSize) -> Self {
        let from_top = Self {
            edge: Edge::Top,
            depth: cutout.bottom,
        };
        let others = [
            Self {
                edge: Edge::Bottom,
                depth: size.height.saturating_sub(cutout.top),
            },
            Self {
                edge: Edge::Left,
                depth: cutout.right,
            },
            Self {
                edge: Edge::Right,
                depth: size.width.saturating_sub(cutout.left),
            },
        ];
        others.into_iter().fold(from_top, |shallowest, other| {
            if other.order() < shallowest.order() {
                other
            } else {
                shallowest
            }
        })
    }

    fn order(self) -> (u32, u8) {
        (self.depth, tie_rank(self.edge))
    }
}

const fn tie_rank(edge: Edge) -> u8 {
    match edge {
        Edge::Top => 0,
        Edge::Bottom => 1,
        Edge::Left => 2,
        Edge::Right => 3,
    }
}
