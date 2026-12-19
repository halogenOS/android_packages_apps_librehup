// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::PixelSize;
use librehup_shell_insets::{PixelCutout, PixelInsets, PixelWindowInsets};

use crate::InsetStrips;

const SCREEN: PixelSize = PixelSize {
    width: 1280,
    height: 720,
};

fn insets(visible: PixelInsets, cutouts: Vec<PixelCutout>) -> PixelWindowInsets {
    PixelWindowInsets {
        visible,
        stable: PixelInsets::default(),
        cutouts,
        stable_cutouts: Vec::new(),
    }
}

fn bottom_bar(bottom: u32) -> PixelInsets {
    PixelInsets {
        bottom,
        ..PixelInsets::default()
    }
}

#[test]
fn without_cutouts_the_strips_are_the_visible_insets() {
    let visible = PixelInsets {
        left: 0,
        top: 0,
        right: 420,
        bottom: 96,
    };

    let strips = InsetStrips::clearing(&insets(visible, Vec::new()), SCREEN);

    let expected = InsetStrips {
        left: 0,
        top: 0,
        right: 420,
        bottom: 96,
    };
    assert_eq!(strips, expected);
}

#[test]
fn a_cutout_deepens_the_strip_that_clears_it_with_the_least_depth() {
    let near_the_left = PixelCutout {
        left: 16,
        top: 200,
        right: 136,
        bottom: 520,
    };
    let near_the_bottom = PixelCutout {
        left: 500,
        top: 600,
        right: 800,
        bottom: 700,
    };

    let strips = InsetStrips::clearing(
        &insets(bottom_bar(96), vec![near_the_left, near_the_bottom]),
        SCREEN,
    );

    let expected = InsetStrips {
        left: 136,
        top: 0,
        right: 0,
        bottom: 120,
    };
    assert_eq!(strips, expected);
}

#[test]
fn a_cutout_inside_a_deeper_strip_leaves_the_strip_as_it_is() {
    let inside_the_bar = PixelCutout {
        left: 40,
        top: 660,
        right: 120,
        bottom: 700,
    };

    let strips = InsetStrips::clearing(&insets(bottom_bar(96), vec![inside_the_bar]), SCREEN);

    assert_eq!(strips.bottom, 96);
    assert_eq!((strips.left, strips.top, strips.right), (0, 0, 0));
}

#[test]
fn a_cutout_as_deep_from_the_top_as_from_a_side_is_cleared_from_the_top() {
    let corner = PixelCutout {
        left: 0,
        top: 0,
        right: 80,
        bottom: 80,
    };

    let strips = InsetStrips::clearing(&insets(PixelInsets::default(), vec![corner]), SCREEN);

    let expected = InsetStrips {
        left: 0,
        top: 80,
        right: 0,
        bottom: 0,
    };
    assert_eq!(strips, expected);
}
