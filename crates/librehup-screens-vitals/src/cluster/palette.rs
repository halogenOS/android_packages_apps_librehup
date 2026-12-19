// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::Color;
use librehup_screens_theme::VehicleColors;
use librehup_vitals_app::CruiseTone;

use super::dials::DialTones;
use super::scene::SceneTones;
use super::vehicle::VehicleTones;

const DESIGN_ACCENT: u32 = 0x68_d3_ff;

#[derive(Clone, Copy, Debug)]
pub(super) struct Turn(f64);

impl Turn {
    fn of(accent: Color) -> Self {
        let hue = |color: Color| color.to_oklch()[2];
        Self(hue(accent) - hue(Color::rgb(DESIGN_ACCENT)))
    }

    pub(super) fn tone(self, hex: u32) -> Color {
        let [lightness, chroma, hue] = Color::rgb(hex).to_oklch();
        Color::oklch(lightness, chroma, hue + self.0)
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Palette {
    pub page: Color,
    pub raised: Color,
    pub ink: Color,
    pub muted: Color,
    pub accent: Color,
    pub danger: Color,
    pub dials: DialTones,
    pub scene: SceneTones,
    pub vehicle: VehicleTones,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct CruiseTones {
    pub value: Color,
    pub fill: Color,
    pub rim: Color,
}

impl Palette {
    pub(super) fn of(colors: &VehicleColors) -> Self {
        let turn = Turn::of(colors.primary);
        Self {
            page: colors.surface,
            raised: colors.raised,
            ink: colors.on_surface,
            muted: colors.on_surface_variant,
            accent: colors.primary,
            danger: colors.danger,
            dials: DialTones::of(turn),
            scene: SceneTones::of(turn),
            vehicle: VehicleTones::of(turn),
        }
    }

    pub(super) fn cruise(&self, tone: CruiseTone) -> CruiseTones {
        let tones = |value, fill, rim| CruiseTones { value, fill, rim };
        match tone {
            CruiseTone::Accent => tones(self.accent, self.accent, self.accent),
            CruiseTone::Muted => tones(self.muted, Color::TRANSPARENT, self.muted),
            CruiseTone::Plain => tones(self.ink, Color::TRANSPARENT, self.dials.faint),
        }
    }
}
