// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::{Color, ColorScheme};
use librehup_settings_core::AppearanceMode;
use librehup_vehicle_data::Daylight;

use crate::{SystemPalettes, VehicleTheme};

#[derive(Clone, Debug, PartialEq)]
pub struct VehicleLook {
    pub appearance: AppearanceMode,
    pub vehicle: Option<Daylight>,
    pub device_dark: bool,
    pub palettes: SystemPalettes,
    pub icons_themed: bool,
}

impl VehicleLook {
    #[must_use]
    pub const fn color_scheme(&self) -> ColorScheme {
        match self.appearance {
            AppearanceMode::Light => ColorScheme::Light,
            AppearanceMode::Dark => ColorScheme::Dark,
            AppearanceMode::Automatic => match (self.vehicle, self.device_dark) {
                (Some(Daylight::Night), _) | (None, true) => ColorScheme::Dark,
                (Some(Daylight::Day), _) | (None, false) => ColorScheme::Light,
            },
        }
    }

    #[must_use]
    pub fn theme(&self) -> VehicleTheme {
        VehicleTheme::vehicle(&self.palettes, self.color_scheme())
    }

    #[must_use]
    pub fn themes(&self) -> PartThemes {
        PartThemes::new(&self.palettes, self.color_scheme())
    }

    #[must_use]
    pub fn icon_theme(&self) -> Option<IconTheme> {
        self.icons_themed
            .then(|| IconTheme::of(&self.palettes, self.color_scheme()))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IconTheme {
    pub background: Color,
    pub foreground: Color,
}

impl IconTheme {
    fn of(palettes: &SystemPalettes, color_scheme: ColorScheme) -> Self {
        let SystemPalettes {
            accent1, accent2, ..
        } = palettes;
        match color_scheme {
            ColorScheme::Light => Self {
                background: accent1.tone::<90>(),
                foreground: accent1.tone::<30>(),
            },
            ColorScheme::Dark => Self {
                background: accent2.tone::<20>(),
                foreground: accent1.tone::<80>(),
            },
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PartLook {
    Vehicle,
    Night,
}

impl PartLook {
    #[must_use]
    pub const fn theme(self, themes: &PartThemes) -> &VehicleTheme {
        match self {
            Self::Vehicle => &themes.vehicle,
            Self::Night => &themes.night,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PartThemes {
    pub vehicle: VehicleTheme,
    pub night: VehicleTheme,
}

impl PartThemes {
    #[must_use]
    pub fn new(palettes: &SystemPalettes, color_scheme: ColorScheme) -> Self {
        Self {
            vehicle: VehicleTheme::vehicle(palettes, color_scheme),
            night: VehicleTheme::vehicle(palettes, ColorScheme::Dark),
        }
    }
}
