// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

use lavashell_core::prelude::{Color, ColorScheme};
use librehup_screens_test_support::Wallpaper;
use librehup_screens_theme::{IconTheme, PartLook, VehicleLook, VehicleTheme};
use librehup_settings_core::AppearanceMode;
use librehup_vehicle_data::Daylight;

const BLUE: Wallpaper = Wallpaper { hue: 250.0 };
const ORANGE: Wallpaper = Wallpaper { hue: 60.0 };

fn look(vehicle: Option<Daylight>, device_dark: bool) -> VehicleLook {
    VehicleLook {
        appearance: AppearanceMode::Automatic,
        vehicle,
        device_dark,
        palettes: BLUE.palettes(),
        icons_themed: false,
    }
}

fn themed(wallpaper: Wallpaper, vehicle: Daylight) -> VehicleLook {
    VehicleLook {
        appearance: AppearanceMode::Automatic,
        vehicle: Some(vehicle),
        device_dark: false,
        palettes: wallpaper.palettes(),
        icons_themed: true,
    }
}

fn shade(wallpaper: Wallpaper, tone: f64, chroma: f64) -> Color {
    Color::oklch(tone / 100.0, chroma, wallpaper.hue)
}

const ACCENT1_CHROMA: f64 = 0.12;
const ACCENT2_CHROMA: f64 = 0.04;

#[test]
fn the_reading_of_the_vehicle_wins_and_the_dark_mode_of_the_device_decides_until_it_arrives() {
    let table = [
        (None, true, ColorScheme::Dark),
        (None, false, ColorScheme::Light),
        (Some(Daylight::Day), true, ColorScheme::Light),
        (Some(Daylight::Night), false, ColorScheme::Dark),
        (Some(Daylight::Night), true, ColorScheme::Dark),
        (Some(Daylight::Day), false, ColorScheme::Light),
    ];
    for (vehicle, device_dark, expected) in table {
        let look = look(vehicle, device_dark);
        assert_eq!(
            look.color_scheme(),
            expected,
            "vehicle {vehicle:?}, device dark {device_dark}"
        );
        assert_eq!(
            look.theme(),
            VehicleTheme::vehicle(&look.palettes, expected)
        );
    }
}

#[test]
fn the_device_switching_to_dark_mode_turns_the_screen_night_while_the_vehicle_is_silent() {
    let before = look(None, false);
    let after = VehicleLook {
        device_dark: true,
        ..before
    };

    assert_eq!(before.color_scheme(), ColorScheme::Light);
    assert_eq!(after.color_scheme(), ColorScheme::Dark);
}

#[test]
fn the_device_switching_to_dark_mode_leaves_the_day_the_vehicle_sent() {
    let before = look(Some(Daylight::Day), false);
    let after = VehicleLook {
        device_dark: true,
        ..before
    };

    assert_eq!(after.color_scheme(), ColorScheme::Light);
}

#[test]
fn a_new_connection_follows_the_device_until_its_vehicle_sends_night() {
    let next_connection = look(None, false);
    assert_eq!(next_connection.color_scheme(), ColorScheme::Light);

    let vehicle_sent_night = VehicleLook {
        vehicle: Some(Daylight::Night),
        ..next_connection
    };
    assert_eq!(vehicle_sent_night.color_scheme(), ColorScheme::Dark);
}

#[test]
fn new_wallpaper_colours_recolour_the_screen_in_the_same_look() {
    let blue = look(Some(Daylight::Night), false);
    let orange = VehicleLook {
        palettes: ORANGE.palettes(),
        ..blue
    };

    assert_eq!(
        orange.theme(),
        VehicleTheme::vehicle(&ORANGE.palettes(), ColorScheme::Dark)
    );
    assert_eq!(orange.color_scheme(), blue.color_scheme());
    assert_ne!(
        orange.theme().colors.backdrop_start,
        blue.theme().colors.backdrop_start
    );
    assert_ne!(orange.theme().colors.primary, blue.theme().colors.primary);
}

#[test]
fn the_night_theme_keeps_the_wallpaper_colours_by_day() {
    for wallpaper in [BLUE, ORANGE] {
        let day = VehicleLook {
            palettes: wallpaper.palettes(),
            ..look(Some(Daylight::Day), false)
        };
        let night = VehicleLook {
            vehicle: Some(Daylight::Night),
            ..day
        };

        assert_eq!(day.themes().night, night.theme());
        assert_eq!(night.themes().night, night.theme());
        assert_eq!(day.themes().vehicle, day.theme());
    }
}

#[test]
fn a_part_that_stays_night_takes_the_night_theme_and_every_other_part_the_vehicle_look() {
    let day = look(Some(Daylight::Day), false);
    let themes = day.themes();

    assert_eq!(PartLook::Night.theme(&themes), &themes.night);
    assert_eq!(themes.night.color_scheme(), ColorScheme::Dark);
    assert_eq!(PartLook::Vehicle.theme(&themes), &day.theme());
}

#[test]
fn themed_icons_take_the_shades_of_aosp_by_day_and_at_night() {
    assert_eq!(
        themed(BLUE, Daylight::Day).icon_theme(),
        Some(IconTheme {
            background: shade(BLUE, 90.0, ACCENT1_CHROMA),
            foreground: shade(BLUE, 30.0, ACCENT1_CHROMA),
        })
    );
    assert_eq!(
        themed(BLUE, Daylight::Night).icon_theme(),
        Some(IconTheme {
            background: shade(BLUE, 20.0, ACCENT2_CHROMA),
            foreground: shade(BLUE, 80.0, ACCENT1_CHROMA),
        })
    );
}

#[test]
fn themed_icons_follow_the_wallpaper() {
    assert_eq!(
        themed(ORANGE, Daylight::Night).icon_theme(),
        Some(IconTheme {
            background: shade(ORANGE, 20.0, ACCENT2_CHROMA),
            foreground: shade(ORANGE, 80.0, ACCENT1_CHROMA),
        })
    );
}

#[test]
fn a_chosen_appearance_mode_overrides_both_the_vehicle_and_the_device() {
    for (appearance, expected) in [
        (AppearanceMode::Light, ColorScheme::Light),
        (AppearanceMode::Dark, ColorScheme::Dark),
    ] {
        for vehicle in [None, Some(Daylight::Day), Some(Daylight::Night)] {
            for device_dark in [false, true] {
                let forced = VehicleLook {
                    appearance,
                    ..look(vehicle, device_dark)
                };
                assert_eq!(
                    forced.color_scheme(),
                    expected,
                    "appearance {appearance:?}, vehicle {vehicle:?}, device dark {device_dark}"
                );
                assert_eq!(
                    forced.theme(),
                    VehicleTheme::vehicle(&forced.palettes, expected)
                );
            }
        }
    }
}

#[test]
fn icons_keep_their_own_colours_while_they_are_not_themed() {
    let unthemed = VehicleLook {
        icons_themed: false,
        ..themed(BLUE, Daylight::Night)
    };

    assert_eq!(unthemed.icon_theme(), None);
}
