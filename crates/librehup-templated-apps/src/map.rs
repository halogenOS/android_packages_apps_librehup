// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MapGesture {
    Scroll {
        dx: f64,
        dy: f64,
    },
    Fling {
        vx: f64,
        vy: f64,
    },
    Scale {
        focus_x: f64,
        focus_y: f64,
        factor: f64,
    },
    Click {
        x: f64,
        y: f64,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct VisibleArea {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MapViewport {
    pub width: u32,
    pub height: u32,
    pub dpi: u32,
    pub visible_area: Option<VisibleArea>,
}
