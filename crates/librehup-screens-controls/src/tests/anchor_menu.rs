// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::constant;
use lavashell_core::prelude::{Dp, NonNegativeDp, Rect, Size};

use crate::{MenuRun, MenuSide, MenuStyle, menu_backdrop, place_anchored_plate};

const STYLE: MenuStyle = MenuStyle {
    post: Dp::new(16.0),
    post_width: Dp::new(16.0),
    fuse: Dp::new(8.0),
    radius: Dp::new(16.0),
    padding: Dp::new(6.0),
    margin: Dp::new(6.0),
    disc_column: Dp::new(48.0),
    backdrop: constant!(menu_backdrop(
        Dp::new(12.0),
        constant!(NonNegativeDp::try_new(Dp::new(20.0))),
    )),
};

#[test]
fn places_above_the_disc_when_it_fits_and_falls_back_below_near_the_top() {
    let bounds = Rect::new(Dp::ZERO, Dp::ZERO, Dp::new(800.0), Dp::new(480.0));
    let plate = Size::new(Dp::new(220.0), Dp::new(64.0));

    let lower_disc = Rect::new(Dp::new(40.0), Dp::new(200.0), Dp::new(48.0), Dp::new(48.0));
    let above = place_anchored_plate(lower_disc, bounds, plate, MenuRun::FromDiscStart, STYLE);
    assert_eq!(above.side, MenuSide::Above);
    assert_eq!(
        above.plate.y + above.plate.height + STYLE.post,
        lower_disc.y
    );
    assert_eq!(
        above.post.x,
        lower_disc.x + lower_disc.width / 2.0 - STYLE.post_width / 2.0
    );
    assert_eq!(above.post.y, above.plate.y + above.plate.height);

    let top_disc = Rect::new(Dp::new(40.0), Dp::new(16.0), Dp::new(48.0), Dp::new(48.0));
    let below = place_anchored_plate(top_disc, bounds, plate, MenuRun::FromDiscStart, STYLE);
    assert_eq!(below.side, MenuSide::Below);
    assert_eq!(below.plate.y, top_disc.y + top_disc.height + STYLE.post);
    assert_eq!(
        below.post.x,
        top_disc.x + top_disc.width / 2.0 - STYLE.post_width / 2.0
    );
    assert_eq!(below.post.y, top_disc.y + top_disc.height);
}

#[test]
fn toward_middle_runs_right_from_the_left_half_and_left_from_the_right_half() {
    let bounds = Rect::new(Dp::ZERO, Dp::ZERO, Dp::new(800.0), Dp::new(480.0));
    let plate = Size::new(Dp::new(220.0), Dp::new(64.0));

    let left_disc = Rect::new(Dp::new(100.0), Dp::new(360.0), Dp::new(48.0), Dp::new(48.0));
    let left_placed = place_anchored_plate(left_disc, bounds, plate, MenuRun::TowardMiddle, STYLE);
    assert_eq!(left_placed.plate.x, left_disc.x);
    assert_eq!(
        left_placed.post.x,
        left_disc.x + left_disc.width / 2.0 - STYLE.post_width / 2.0
    );

    let right_disc = Rect::new(Dp::new(650.0), Dp::new(360.0), Dp::new(48.0), Dp::new(48.0));
    let right_placed =
        place_anchored_plate(right_disc, bounds, plate, MenuRun::TowardMiddle, STYLE);
    assert_eq!(
        right_placed.plate.x + right_placed.plate.width,
        right_disc.x + right_disc.width
    );
    assert_eq!(
        right_placed.post.x,
        right_disc.x + right_disc.width / 2.0 - STYLE.post_width / 2.0
    );
}

#[test]
fn from_disc_start_clamps_sideways_at_the_right_edge_while_keeping_the_post_on_the_disc() {
    let bounds = Rect::new(Dp::ZERO, Dp::ZERO, Dp::new(800.0), Dp::new(480.0));
    let plate = Size::new(Dp::new(220.0), Dp::new(64.0));
    let right_disc = Rect::new(Dp::new(700.0), Dp::new(200.0), Dp::new(48.0), Dp::new(48.0));

    let placed = place_anchored_plate(right_disc, bounds, plate, MenuRun::FromDiscStart, STYLE);

    assert_eq!(
        placed.plate.x + placed.plate.width,
        bounds.x + bounds.width - STYLE.margin
    );
    assert_eq!(
        placed.post.x,
        right_disc.x + right_disc.width / 2.0 - STYLE.post_width / 2.0
    );
}

#[test]
fn falls_back_below_without_covering_its_disc_when_the_plate_fits_neither_above_nor_below() {
    let bounds = Rect::new(Dp::ZERO, Dp::ZERO, Dp::new(800.0), Dp::new(100.0));
    let plate = Size::new(Dp::new(220.0), Dp::new(64.0));
    let disc = Rect::new(Dp::new(100.0), Dp::new(26.0), Dp::new(48.0), Dp::new(48.0));

    let placed = place_anchored_plate(disc, bounds, plate, MenuRun::FromDiscStart, STYLE);

    assert_eq!(placed.side, MenuSide::Below);
    assert_eq!(placed.plate.y, disc.y + disc.height + STYLE.post);
    assert_eq!(placed.post.y, disc.y + disc.height);
    assert_eq!(
        placed.post.x,
        disc.x + disc.width / 2.0 - STYLE.post_width / 2.0
    );
    assert!(placed.plate.y >= disc.y + disc.height);
}
