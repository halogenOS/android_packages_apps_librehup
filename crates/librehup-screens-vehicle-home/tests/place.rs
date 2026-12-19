// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::{Dp, Rect, Size};
use librehup_screens_vehicle_home::{CardPlace, PassengerSide};
use librehup_shell_insets::Edge;

fn size(width: f64, height: f64) -> Size {
    Size::new(Dp::new(width), Dp::new(height))
}

fn room(width: f64, height: f64) -> Rect {
    Rect::new(Dp::new(0.0), Dp::new(0.0), Dp::new(width), Dp::new(height))
}

#[test]
fn beside_a_home_app_a_landscape_screen_puts_the_cards_in_the_passenger_column() {
    for (passenger, edge) in [
        (PassengerSide::Left, Edge::Left),
        (PassengerSide::Right, Edge::Right),
    ] {
        let place = CardPlace::beside_home_app(size(1280.0, 720.0), passenger);

        assert_eq!(place, CardPlace::PassengerColumn(passenger));
        assert_eq!(place.edge(), Some(edge));
    }
}

#[test]
fn beside_a_home_app_a_screen_less_than_1_2_times_as_wide_as_high_puts_the_cards_in_a_band() {
    let nearly_square = CardPlace::beside_home_app(size(1000.0, 840.0), PassengerSide::Right);
    let just_wide = CardPlace::beside_home_app(size(1200.0, 1000.0), PassengerSide::Right);

    assert_eq!(nearly_square, CardPlace::PortraitBand);
    assert_eq!(nearly_square.edge(), Some(Edge::Bottom));
    assert_eq!(just_wide, CardPlace::PassengerColumn(PassengerSide::Right));
}

#[test]
fn the_passenger_column_takes_36_percent_of_the_room_between_300_and_340_dp() {
    let right = CardPlace::PassengerColumn(PassengerSide::Right);
    let cases = [
        (900.0, 324.0),
        (600.0, 300.0),
        (1280.0, 340.0),
        (200.0, 200.0),
    ];

    for (width, column) in cases {
        let area = right.area(room(width, 600.0));

        assert_eq!(area.width, Dp::new(column), "{width}");
        assert_eq!(area.x + area.width, Dp::new(width), "{width}");
        assert_eq!(area.height, Dp::new(600.0), "{width}");
    }
    let left = CardPlace::PassengerColumn(PassengerSide::Left).area(room(900.0, 600.0));
    assert_eq!(left.x, Dp::new(0.0));
}

#[test]
fn the_portrait_band_takes_38_percent_of_the_room_height_between_96_and_320_dp() {
    let cases = [(500.0, 190.0), (200.0, 96.0), (1000.0, 320.0)];

    for (height, band) in cases {
        let area = CardPlace::PortraitBand.area(room(720.0, height));

        assert_eq!(area.height, Dp::new(band), "{height}");
        assert_eq!(area.y + area.height, Dp::new(height), "{height}");
        assert_eq!(area.width, Dp::new(720.0), "{height}");
    }
}

#[test]
fn without_a_home_app_the_cards_take_the_whole_room() {
    let whole = room(1280.0, 608.0);

    assert_eq!(CardPlace::WholeRoom.area(whole), whole);
    assert_eq!(CardPlace::WholeRoom.edge(), None);
}
