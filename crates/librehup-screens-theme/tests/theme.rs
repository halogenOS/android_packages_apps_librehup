// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

use lavashell_core::prelude::{
    Color, ColorScheme, Dp, FontRole, FontRoles, RoleFont, Sp, TextScaling,
};
use librehup_screens_test_support::Wallpaper;
use librehup_screens_theme::{DeviceTheme, TypeStyle, VehicleTheme};

const RED: Wallpaper = Wallpaper { hue: 25.0 };

fn lightness(color: Color) -> f64 {
    color.to_oklab()[0]
}

fn vehicle_theme() -> VehicleTheme {
    VehicleTheme::vehicle(&Wallpaper::default().palettes(), ColorScheme::Dark)
}

#[test]
fn the_device_error_roles_match_on_every_device() {
    let blue = DeviceTheme::device(&Wallpaper::default().dark_roles()).colors;
    let red = DeviceTheme::device(&RED.dark_roles()).colors;

    assert_ne!(blue.primary, red.primary);
    assert_eq!(
        [
            blue.error,
            blue.on_error,
            blue.error_container,
            blue.on_error_container
        ],
        [
            red.error,
            red.on_error,
            red.error_container,
            red.on_error_container
        ]
    );
}

#[test]
fn the_card_of_a_page_is_lighter_than_the_page_by_day_and_at_night() {
    for color_scheme in [ColorScheme::Light, ColorScheme::Dark] {
        let colors = VehicleTheme::vehicle(&Wallpaper::default().palettes(), color_scheme).colors;
        assert!(lightness(colors.raised) > lightness(colors.surface));
    }
}

#[test]
fn the_device_screen_is_dark() {
    let device = DeviceTheme::device(&Wallpaper::default().dark_roles());

    assert_eq!(device.color_scheme(), ColorScheme::Dark);
}

#[test]
fn the_device_interaction_style_uses_the_palette_for_caret_placeholder_and_selection() {
    let device = DeviceTheme::device(&Wallpaper::default().dark_roles());
    let style = device.interaction_style();

    assert_eq!(style.caret, Some(device.colors.primary));
    assert_eq!(style.placeholder, Some(device.colors.on_surface_variant));
    assert_eq!(
        style.selection,
        Some(device.colors.primary.with_alpha(0.35))
    );
}

#[test]
fn the_color_scheme_changes_only_colours_and_elevation() {
    let palettes = Wallpaper::default().palettes();
    let light = VehicleTheme::vehicle(&palettes, ColorScheme::Light);
    let dark = VehicleTheme::vehicle(&palettes, ColorScheme::Dark);

    assert_eq!(light.color_scheme(), ColorScheme::Light);
    assert_eq!(dark.color_scheme(), ColorScheme::Dark);
    assert_eq!(light.typography, dark.typography);
    assert_eq!(light.spacing, dark.spacing);
    assert_ne!(light.colors, dark.colors);
    assert_ne!(light.elevation(), dark.elevation());
}

#[test]
fn the_palettes_change_only_colours() {
    let blue = vehicle_theme();
    let red = VehicleTheme::vehicle(&RED.palettes(), ColorScheme::Dark);

    assert_eq!(blue.typography, red.typography);
    assert_eq!(blue.elevation(), red.elevation());
    assert_ne!(blue.colors, red.colors);
}

#[test]
fn selected_text_changes_only_its_weight() {
    let control = vehicle_theme().typography.control;
    let selected = control.selected();

    assert_ne!(selected.weight, control.weight);
    assert_eq!(
        selected,
        TypeStyle {
            weight: selected.weight,
            ..control
        }
    );
}

#[test]
fn tracking_in_sp_becomes_letter_spacing_relative_to_the_size() {
    let theme = vehicle_theme();
    let body = theme.typography.body_large;
    let tracked = body.with_tracking(Sp::new(0.8));

    let spacing = tracked
        .style(theme.colors.on_surface, &FontRoles::default())
        .letter_spacing
        .get()
        * body.size.get();
    assert!((spacing - 0.8).abs() < 1e-12);
}

#[test]
fn type_style_uses_the_family_of_its_font_role() {
    let theme = vehicle_theme();
    let fonts = FontRoles::default()
        .with(FontRole::Display, &RoleFont::new("Inter Display"))
        .with(FontRole::Body, &RoleFont::new("Inter"));

    let display = theme
        .typography
        .display_small
        .style(theme.colors.on_surface, &fonts);
    let body = theme
        .typography
        .body_large
        .style(theme.colors.on_surface, &fonts);

    assert_eq!(display.family, "Inter Display");
    assert_eq!(body.family, "Inter");
    assert_eq!(display.weight, theme.typography.display_small.weight);
    assert_eq!(body.weight, theme.typography.body_large.weight);
}

#[test]
fn a_line_has_the_same_proportion_to_the_type_size_under_any_text_scaling() {
    let body = vehicle_theme().typography.body_medium;
    let Some(line) = body.line_height else {
        panic!("the body style sets its line height");
    };
    let Some(flattening) = TextScaling::table([
        (Sp::new(10.0), Dp::new(20.0)),
        (Sp::new(30.0), Dp::new(36.0)),
    ]) else {
        panic!("the scaling table of the test is valid");
    };
    for scaling in [TextScaling::default(), flattening] {
        let Some(scaled) = body.line_height_under(&scaling) else {
            panic!("a style with a line height has one under every scaling");
        };
        let proportion = scaled.get() / scaling.to_dp(body.size).get();
        assert!((proportion - line.get() / body.size.get()).abs() < 1e-12);
    }
}
