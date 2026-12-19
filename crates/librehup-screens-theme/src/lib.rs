// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

mod colors;
mod dark_roles;
mod look;
mod palettes;
mod typography;

pub use colors::{Colors, DeviceColors, VehicleColors};
pub use dark_roles::DarkRoles;
use lavashell_core::{constant, prelude::*};
pub use look::{IconTheme, PartLook, PartThemes, VehicleLook};
pub use palettes::{ShadeTone, SystemPalette, SystemPaletteName, SystemPalettes};
pub use typography::{TypeStyle, Typography};

#[derive(Clone, Debug, PartialEq)]
pub struct Theme<C> {
    pub colors: C,
    pub typography: Typography,
    pub spacing: Spacing,
}

pub type VehicleTheme = Theme<VehicleColors>;
pub type DeviceTheme = Theme<DeviceColors>;

impl<C: Colors> Theme<C> {
    fn with_colors(colors: C) -> Self {
        Self {
            colors,
            typography: Typography::default(),
            spacing: Spacing::default(),
        }
    }

    #[must_use]
    pub fn color_scheme(&self) -> ColorScheme {
        self.colors.color_scheme()
    }

    #[must_use]
    pub fn elevation(&self) -> Elevation {
        Elevation::new(self.color_scheme())
    }
}

const FROST: Backdrop = constant!(Backdrop::blur(Dp::new(18.0)));

impl VehicleTheme {
    #[must_use]
    pub fn vehicle(palettes: &SystemPalettes, color_scheme: ColorScheme) -> Self {
        Self::with_colors(VehicleColors::new(palettes, color_scheme))
    }

    #[must_use]
    pub fn frost(&self) -> Material {
        Material::new(self.colors.scrim).backdrop(FROST)
    }
}

const TEXT_SELECTION_ALPHA: f64 = 0.35;

impl DeviceTheme {
    #[must_use]
    pub fn device(roles: &DarkRoles) -> Self {
        Self::with_colors(DeviceColors::new(roles))
    }

    #[must_use]
    pub fn interaction_style(&self) -> InteractionStyle {
        InteractionStyle {
            placeholder: Some(self.colors.on_surface_variant),
            caret: Some(self.colors.primary),
            selection: Some(self.colors.primary.with_alpha(TEXT_SELECTION_ALPHA)),
            ..InteractionStyle::default()
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spacing {
    pub page: Dp,
    pub gap: Dp,
    pub touch: Dp,
    pub icon: Dp,
}

impl Default for Spacing {
    fn default() -> Self {
        Self {
            page: Dp::new(12.0),
            gap: Dp::new(12.0),
            touch: Dp::new(48.0),
            icon: Dp::new(24.0),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Elevation {
    floating: Option<Shadow>,
}

const FLOATING: Shadow = constant!(Shadow::new(
    Color::TRANSPARENT,
    Dp::new(6.0),
    Point::new(Dp::new(1.2), Dp::new(1.6)),
));

impl Elevation {
    fn new(color_scheme: ColorScheme) -> Self {
        let floating = match color_scheme {
            ColorScheme::Light => Some(Shadow {
                color: Color::rgb(0x00_0000).with_alpha(0.5),
                ..FLOATING
            }),
            ColorScheme::Dark => None,
        };
        Self { floating }
    }

    #[must_use]
    pub fn floating(&self, material: Material) -> Material {
        match self.floating {
            Some(shadow) => material.shadow(shadow),
            None => material,
        }
    }
}
