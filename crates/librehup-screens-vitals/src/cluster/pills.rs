// SPDX-License-Identifier: GPL-3.0-only
use lavashell_components::UiExt;
use lavashell_core::prelude::{Align, Dp, Icon, Modifier, Rect, Size, Ui};
use librehup_screens_controls::{
    LevelBar, StyledLine, compose_icon, compose_level_bar, compose_line, pill,
};
use librehup_vitals_app::{Figure, FuelPill, LengthUnit, Pills, ShownFuel};

use super::{FIGURE, Overlay, compose_value};
use crate::part::Part;

const PILLS: Dp = Dp::new(308.0);
const HEIGHT: Dp = Dp::new(40.0);
const BETWEEN_PILLS: Dp = Dp::new(12.0);
const PADDING_X: Dp = Dp::new(18.0);
const INSIDE_GAP: Dp = Dp::new(10.0);
const FUEL_GLYPH: Dp = Dp::new(22.0);
const FUEL_BAR: Size = Size::new(Dp::new(56.0), Dp::new(6.0));
const SURFACE_ALPHA: f64 = 0.9;
const TRACK_ALPHA: f64 = 0.22;

impl Overlay<'_> {
    pub(super) fn compose_pills(&self, ui: &mut Ui, pills: Pills, fuel_glyph: &'static Icon) {
        let layout = &self.layout;
        let drawn = Rect::new(Dp::ZERO, layout.top + PILLS, layout.width, HEIGHT);
        let band = layout.in_page(drawn);
        let across = (Modifier::new().out_of_flow())
            .offset(band.x, band.center().y - HEIGHT / 2.0)
            .size(band.width, HEIGHT)
            .align_items(Align::Center);
        let row = (Modifier::new().tag(Part::Pills.tag()))
            .gap(BETWEEN_PILLS)
            .align_items(Align::Center)
            .visual_scale(layout.scale());
        ui.row(across, |ui| {
            ui.space(Modifier::new());
            ui.row(row, |ui| {
                if let Some(fuel) = pills.fuel {
                    self.compose_fuel(ui, fuel, fuel_glyph);
                }
                if let Some(altitude) = pills.altitude {
                    self.compose_altitude(ui, altitude);
                }
            });
            ui.space(Modifier::new());
        });
    }

    fn compose_fuel(&self, ui: &mut Ui, fuel: FuelPill, glyph: &'static Icon) {
        let (muted, words) = (self.palette.muted, self.theme.typography.title_medium);
        self.compose_pill(ui, Modifier::new(), |ui| {
            compose_icon(ui, glyph, FUEL_GLYPH, muted, Modifier::new());
            if let Some(level) = fuel.level {
                let percent = level.percent().to_string();
                let name = Modifier::new().accessible_name(self.text.fuel_name(level));
                self.compose_figure(ui, (&percent, self.text.words.percent), name);
                self.compose_fuel_bar(ui, level);
            }
            if let Some(range) = fuel.range {
                let name = Modifier::new().accessible_name(self.text.range_name(range));
                compose_line(ui, self.text.range(range), words, muted, name);
            }
        });
    }

    fn compose_altitude(&self, ui: &mut Ui, altitude: Figure<LengthUnit>) {
        let (value, unit) = (altitude.value.to_string(), self.text.unit(altitude.unit));
        let name = self.text.altitude_name(altitude);
        let label = (self.theme.typography.title_medium, self.palette.muted);
        self.compose_pill(ui, Modifier::new().accessible_name(name), |ui| {
            compose_line(
                ui,
                self.text.words.altitude,
                label.0,
                label.1,
                Modifier::new(),
            );
            self.compose_figure(ui, (&value, unit), Modifier::new());
        });
    }

    fn compose_figure(&self, ui: &mut Ui, (value, unit): (&str, &str), modifier: Modifier) {
        let figure = StyledLine {
            text: value,
            style: FIGURE,
            color: self.palette.ink,
        };
        let unit = StyledLine {
            text: unit,
            style: self.theme.typography.title_medium,
            color: self.palette.muted,
        };
        compose_value(ui, figure, Some(unit), modifier);
    }

    fn compose_fuel_bar(&self, ui: &mut Ui, level: ShownFuel) {
        let bar = LevelBar {
            share: level.share(),
            fill: self.palette.ink,
            track: self.palette.muted.with_alpha(TRACK_ALPHA),
        };
        compose_level_bar(ui, bar, FUEL_BAR, Modifier::new());
    }

    fn compose_pill(&self, ui: &mut Ui, modifier: Modifier, content: impl FnOnce(&mut Ui)) {
        let surface = modifier
            .height(HEIGHT)
            .clip(pill(HEIGHT))
            .background(self.palette.raised.with_alpha(SURFACE_ALPHA))
            .padding_xy(PADDING_X, Dp::ZERO)
            .gap(INSIDE_GAP)
            .align_items(Align::Center);
        ui.row(surface, content);
    }
}
