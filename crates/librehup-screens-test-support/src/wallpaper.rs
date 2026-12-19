// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::Color;
use librehup_screens_theme::{DarkRoles, SystemPalette, SystemPalettes};

#[derive(Clone, Copy, Debug)]
pub struct Wallpaper {
    pub hue: f64,
}

impl Default for Wallpaper {
    fn default() -> Self {
        Self { hue: 250.0 }
    }
}

impl Wallpaper {
    #[must_use]
    pub fn palettes(self) -> SystemPalettes {
        let palette = |chroma| {
            SystemPalette::from_fn(|shade| self.color(f64::from(shade.tone()) / 100.0, chroma))
        };
        SystemPalettes {
            accent1: palette(0.12),
            accent2: palette(0.04),
            neutral1: palette(0.01),
            neutral2: palette(0.02),
        }
    }

    #[must_use]
    pub fn dark_roles(self) -> DarkRoles {
        let accent = |lightness| self.color(lightness, 0.12);
        let neutral = |lightness| self.color(lightness, 0.01);
        DarkRoles {
            primary: accent(0.8),
            on_primary: accent(0.2),
            primary_container: accent(0.3),
            on_primary_container: accent(0.9),
            secondary_container: accent(0.35),
            on_secondary_container: accent(0.9),
            surface: neutral(0.06),
            on_surface: neutral(0.9),
            on_surface_variant: neutral(0.8),
            surface_container_lowest: neutral(0.04),
            surface_container_low: neutral(0.1),
            surface_container_high: neutral(0.17),
            surface_container_highest: neutral(0.22),
            outline: neutral(0.6),
            outline_variant: neutral(0.3),
        }
    }

    fn color(self, lightness: f64, chroma: f64) -> Color {
        Color::oklch(lightness, chroma, self.hue)
    }
}
