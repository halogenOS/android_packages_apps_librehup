// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::{Density, Dp, Insets, NumberError, Px, Rect};
use librehup_shell_insets::{
    Covering, Edge, Layer, PixelCutout, PixelInsets, Shape, WindowInsets, window_insets,
};

const WIDTH: f64 = 1280.0;
const HEIGHT: f64 = 720.0;
const BAR: f64 = 112.0;
const COLUMN: f64 = 340.0;

fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
    Rect::new(Dp::new(x), Dp::new(y), Dp::new(width), Dp::new(height))
}

fn screen() -> Rect {
    rect(0.0, 0.0, WIDTH, HEIGHT)
}

fn insets(top: f64, right: f64, bottom: f64, left: f64) -> Insets {
    Insets {
        top: Dp::new(top),
        right: Dp::new(right),
        bottom: Dp::new(bottom),
        left: Dp::new(left),
    }
}

fn bottom_bar() -> Covering {
    let strip = rect(0.0, HEIGHT - BAR, WIDTH, BAR);
    Covering {
        layer: Layer::Chrome,
        shape: Shape::AlongEdge(Edge::Bottom),
        now: Some(strip),
        at_most: Some(strip),
    }
}

fn card_column_with_one_card() -> Covering {
    let column = rect(WIDTH - COLUMN, 0.0, COLUMN, HEIGHT - BAR);
    let card = rect(WIDTH - COLUMN + 16.0, 16.0, COLUMN - 32.0, 200.0);
    Covering {
        layer: Layer::Cards,
        shape: Shape::AlongEdge(Edge::Right),
        now: Some(card),
        at_most: Some(column),
    }
}

#[test]
fn home_learns_the_room_the_cards_take_now_and_the_room_they_may_take() {
    let coverings = [bottom_bar(), card_column_with_one_card()];

    let home = window_insets(screen(), Layer::Home, &coverings);

    assert_eq!(home.visible, insets(0.0, COLUMN - 16.0, BAR, 0.0));
    assert_eq!(home.stable, insets(0.0, COLUMN, BAR, 0.0));
    assert_eq!(home.cutouts, []);
}

#[test]
fn an_app_window_lies_above_the_cards_so_only_the_bar_insets_it() {
    let coverings = [bottom_bar(), card_column_with_one_card()];

    let app = window_insets(screen(), Layer::Apps, &coverings);

    assert_eq!(app.visible, insets(0.0, 0.0, BAR, 0.0));
    assert_eq!(app.stable, insets(0.0, 0.0, BAR, 0.0));
}

#[test]
fn a_card_is_not_inset_by_the_cards_beside_it_or_by_a_bar_it_does_not_reach() {
    let coverings = [bottom_bar(), card_column_with_one_card()];
    let card = rect(WIDTH - COLUMN + 16.0, 232.0, COLUMN - 32.0, 200.0);

    let insets = window_insets(card, Layer::Cards, &coverings);

    assert_eq!(insets.visible, Insets::default());
    assert_eq!(insets.stable, Insets::default());
}

#[test]
fn a_bar_beside_the_room_of_the_vehicle_insets_by_both() {
    let vehicle_strip = rect(0.0, HEIGHT - 40.0, WIDTH, 40.0);
    let bar = rect(0.0, HEIGHT - 40.0 - BAR, WIDTH, BAR);
    let coverings = [
        Covering {
            layer: Layer::Vehicle,
            shape: Shape::AlongEdge(Edge::Bottom),
            now: Some(vehicle_strip),
            at_most: Some(vehicle_strip),
        },
        Covering {
            layer: Layer::Chrome,
            shape: Shape::AlongEdge(Edge::Bottom),
            now: Some(bar),
            at_most: Some(bar),
        },
    ];

    let app = window_insets(screen(), Layer::Apps, &coverings);

    assert_eq!(app.visible.bottom, Dp::new(40.0 + BAR));
}

#[test]
fn the_vehicle_ui_is_a_cutout_from_the_corner_of_each_window_it_overlaps() {
    let button = rect(1200.0, 20.0, 60.0, 60.0);
    let shown_later = rect(20.0, 20.0, 60.0, 60.0);
    let coverings = [
        Covering {
            layer: Layer::Vehicle,
            shape: Shape::Cutout,
            now: Some(button),
            at_most: Some(button),
        },
        Covering {
            layer: Layer::Vehicle,
            shape: Shape::Cutout,
            now: None,
            at_most: Some(shown_later),
        },
    ];
    let right_half = rect(WIDTH / 2.0, 0.0, WIDTH / 2.0, HEIGHT);

    let insets = window_insets(right_half, Layer::Apps, &coverings);

    assert_eq!(insets.cutouts, [rect(560.0, 20.0, 60.0, 60.0)]);
    assert_eq!(insets.stable_cutouts, [rect(560.0, 20.0, 60.0, 60.0)]);
    let whole = window_insets(screen(), Layer::Apps, &coverings);
    assert_eq!(whole.cutouts, [button]);
    assert_eq!(whole.stable_cutouts, [button, shown_later]);
}

#[test]
fn a_part_on_the_layer_of_the_window_or_below_it_leaves_the_window_alone() {
    let coverings = [bottom_bar(), card_column_with_one_card()];

    let chrome = window_insets(screen(), Layer::Chrome, &coverings);

    assert_eq!(chrome, WindowInsets::default());
}

#[test]
fn lengths_go_to_the_nearest_pixel_at_the_density_of_the_vehicle() -> Result<(), NumberError> {
    let density = Density::from_dpi(240.0)?;
    let through_dp = density.to_dp(Px::new(113.0));
    let coverings = [
        Covering {
            layer: Layer::Chrome,
            shape: Shape::AlongEdge(Edge::Bottom),
            now: Some(rect(0.0, HEIGHT - BAR, WIDTH, BAR)),
            at_most: Some(rect(0.0, HEIGHT - BAR, WIDTH, BAR)),
        },
        Covering {
            layer: Layer::Vehicle,
            shape: Shape::AlongEdge(Edge::Left),
            now: Some(Rect::new(Dp::ZERO, Dp::ZERO, through_dp, Dp::new(HEIGHT))),
            at_most: None,
        },
        Covering {
            layer: Layer::Vehicle,
            shape: Shape::Cutout,
            now: Some(rect(10.0, 10.0, 20.0, 20.0)),
            at_most: None,
        },
    ];

    let pixels = window_insets(screen(), Layer::Apps, &coverings).in_pixels(density)?;

    assert_eq!(
        pixels.visible,
        PixelInsets {
            left: 113,
            top: 0,
            right: 0,
            bottom: 168,
        }
    );
    assert_eq!(pixels.stable.left, 0);
    assert_eq!(
        pixels.cutouts,
        [PixelCutout {
            left: 15,
            top: 15,
            right: 45,
            bottom: 45,
        }]
    );
    Ok(())
}

const KEYBOARD: f64 = 300.0;

fn shown_keyboard() -> Covering {
    Covering {
        layer: Layer::Keyboard,
        shape: Shape::AlongEdge(Edge::Bottom),
        now: Some(rect(0.0, HEIGHT - KEYBOARD, WIDTH, KEYBOARD)),
        at_most: None,
    }
}

#[test]
fn a_shown_keyboard_insets_the_windows_below_it_now_without_changing_the_room_they_keep() {
    let coverings = [bottom_bar(), card_column_with_one_card(), shown_keyboard()];

    for layer in [Layer::Home, Layer::Cards, Layer::Apps, Layer::Chrome] {
        let window = window_insets(screen(), layer, &coverings);

        assert_eq!(window.visible.bottom, Dp::new(KEYBOARD), "{layer:?}");
        assert_eq!(
            window.stable,
            window_insets(screen(), layer, &coverings[..2]).stable
        );
    }
    let vehicle = window_insets(screen(), Layer::Vehicle, &coverings);
    assert_eq!(vehicle.visible, Insets::default());
}

#[test]
fn a_keyboard_lower_than_the_bar_leaves_the_bar_as_the_deepest_inset() {
    let low = rect(0.0, HEIGHT - BAR / 2.0, WIDTH, BAR / 2.0);
    let coverings = [
        bottom_bar(),
        Covering {
            now: Some(low),
            ..shown_keyboard()
        },
    ];

    let app = window_insets(screen(), Layer::Apps, &coverings);

    assert_eq!(app.visible.bottom, Dp::new(BAR));
}
