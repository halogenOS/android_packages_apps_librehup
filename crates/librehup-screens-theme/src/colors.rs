// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::{Color, ColorScheme};

use crate::{DarkRoles, SystemPalettes};

const DANGER: Color = Color::oklch(0.59, 0.19, 29.0);

pub trait Colors {
    fn color_scheme(&self) -> ColorScheme;

    fn on_surface(&self) -> Color;
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VehicleColors {
    color_scheme: ColorScheme,
    pub surface: Color,
    pub raised: Color,
    pub on_surface: Color,
    pub on_surface_variant: Color,
    pub primary: Color,
    pub on_primary: Color,
    pub divider: Color,
    pub backdrop_start: Color,
    pub backdrop_end: Color,
    pub glass: Color,
    pub glass_border: Color,
    pub well: Color,
    pub belt: Color,
    pub launcher_button: Color,
    pub scrim: Color,
    pub letterbox: Color,
    pub app_disc: Color,
    pub on_app_disc: Color,
    pub neutral_container: Color,
    pub danger: Color,
    pub status_low: Color,
    pub status_charging: Color,
}

impl VehicleColors {
    pub(crate) fn new(palettes: &SystemPalettes, color_scheme: ColorScheme) -> Self {
        match color_scheme {
            ColorScheme::Dark => Self::night(palettes),
            ColorScheme::Light => Self::day(palettes),
        }
    }

    fn night(palettes: &SystemPalettes) -> Self {
        let SystemPalettes {
            accent1,
            accent2,
            neutral1,
            neutral2,
        } = palettes;
        let (white, black) = (neutral1.tone::<100>(), neutral1.tone::<0>());
        let on_surface_variant = neutral2.tone::<80>();
        Self {
            color_scheme: ColorScheme::Dark,
            surface: neutral1.tone::<6>(),
            raised: neutral1.tone::<14>(),
            on_surface: neutral1.tone::<96>(),
            on_surface_variant,
            primary: accent1.tone::<80>(),
            on_primary: accent1.tone::<7>(),
            divider: white.with_alpha(0.05),
            backdrop_start: accent2.tone::<20>(),
            backdrop_end: accent2.tone::<30>(),
            glass: neutral1.tone::<3>().with_alpha(0.8),
            glass_border: white.with_alpha(0.039),
            well: white.with_alpha(0.016),
            belt: black.with_alpha(0.4),
            launcher_button: white.with_alpha(0.039),
            scrim: black.with_alpha(0.76),
            letterbox: black,
            app_disc: accent1.tone::<93>().with_alpha(0.64),
            on_app_disc: accent1.tone::<40>(),
            neutral_container: neutral1.tone::<40>(),
            danger: DANGER,
            status_low: Color::rgb(0x00ff_7b72),
            status_charging: Color::rgb(0x005b_e095),
        }
    }

    fn day(palettes: &SystemPalettes) -> Self {
        let SystemPalettes {
            accent1,
            accent2,
            neutral1,
            neutral2,
        } = palettes;
        let (white, black) = (neutral1.tone::<100>(), neutral1.tone::<0>());
        let on_surface_variant = neutral2.tone::<30>();
        let glass = neutral1.tone::<99>().with_alpha(0.5);
        Self {
            color_scheme: ColorScheme::Light,
            surface: neutral2.tone::<94>(),
            raised: white,
            on_surface: neutral1.tone::<10>(),
            on_surface_variant,
            primary: accent1.tone::<30>(),
            on_primary: white,
            divider: neutral2.tone::<80>(),
            backdrop_start: accent2.tone::<90>(),
            backdrop_end: accent2.tone::<95>(),
            glass,
            glass_border: white,
            well: white.with_alpha(0.6),
            belt: black.with_alpha(0.15),
            launcher_button: white.with_alpha(0.85),
            scrim: glass,
            letterbox: neutral1.tone::<87>(),
            app_disc: accent1.tone::<84>().with_alpha(0.9),
            on_app_disc: accent1.tone::<30>(),
            neutral_container: neutral1.tone::<80>(),
            danger: DANGER,
            status_low: Color::rgb(0x00c6_2828),
            status_charging: Color::rgb(0x0013_7333),
        }
    }
}

impl Colors for VehicleColors {
    fn color_scheme(&self) -> ColorScheme {
        self.color_scheme
    }

    fn on_surface(&self) -> Color {
        self.on_surface
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeviceColors {
    pub primary: Color,
    pub on_primary: Color,
    pub primary_container: Color,
    pub on_primary_container: Color,
    pub secondary_container: Color,
    pub on_secondary_container: Color,
    pub error: Color,
    pub on_error: Color,
    pub error_container: Color,
    pub on_error_container: Color,
    pub surface: Color,
    pub on_surface: Color,
    pub on_surface_variant: Color,
    pub surface_container_lowest: Color,
    pub surface_container_low: Color,
    pub surface_container_high: Color,
    pub surface_container_highest: Color,
    pub outline: Color,
    pub outline_variant: Color,
    pub scrim: Color,
}

impl DeviceColors {
    pub(crate) fn new(roles: &DarkRoles) -> Self {
        let &DarkRoles {
            primary,
            on_primary,
            primary_container,
            on_primary_container,
            secondary_container,
            on_secondary_container,
            surface,
            on_surface,
            on_surface_variant,
            surface_container_lowest,
            surface_container_low,
            surface_container_high,
            surface_container_highest,
            outline,
            outline_variant,
        } = roles;
        Self {
            primary,
            on_primary,
            primary_container,
            on_primary_container,
            secondary_container,
            on_secondary_container,
            error: Color::rgb(0x00f2_b8b5),
            on_error: Color::rgb(0x0060_1410),
            error_container: Color::rgb(0x008c_1d18),
            on_error_container: Color::rgb(0x00f9_dedc),
            surface,
            on_surface,
            on_surface_variant,
            surface_container_lowest,
            surface_container_low,
            surface_container_high,
            surface_container_highest,
            outline,
            outline_variant,
            scrim: Color::rgb(0x0000_0000).with_alpha(0.32),
        }
    }
}

impl Colors for DeviceColors {
    fn color_scheme(&self) -> ColorScheme {
        ColorScheme::Dark
    }

    fn on_surface(&self) -> Color {
        self.on_surface
    }
}
