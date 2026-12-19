// SPDX-License-Identifier: GPL-3.0-only
use std::iter::repeat;

use lavashell_components::UiExt;
use lavashell_core::prelude::{Align, Color, Dp, Modifier, Size, Ui};
use librehup_screens_controls::{
    LevelBar, StyledLine, compose_figure_and_unit, compose_level_bar, compose_line, compose_text,
};
use librehup_screens_theme::VehicleColors;
use librehup_vitals_app::{CruiseTone, GaugeTile, ShownFuel, ShownPosition, ShownVitals};

use super::Gauge;
use super::grid::{Cell, Grid};
use crate::copy::VitalsText;
use crate::metrics::{
    CORNERS, FIGURE_TO_UNIT, FIGURES_TO_BAR, FUEL_BAR, FUEL_BAR_NARROWEST, ROWS, TILE_FIGURE,
    TILE_PADDING, TILE_WORDS,
};
use crate::part::Part;

enum TileContent<'a> {
    Figures {
        value: String,
        unit: Option<&'a str>,
        color: Color,
    },
    Words(String),
    Fuel(ShownFuel),
}

impl<'a> TileContent<'a> {
    fn of(tile: &'a GaugeTile, text: &'a VitalsText, colors: &VehicleColors) -> Self {
        let plain = |value: String, unit| Self::Figures {
            value,
            unit,
            color: colors.on_surface,
        };
        match tile {
            GaugeTile::GpsSpeed(speed) => plain(
                speed.figure.value.to_string(),
                Some(text.unit(speed.figure.unit)),
            ),
            GaugeTile::Cruise(cruise) => Self::Figures {
                value: text.cruise_value(cruise.display()),
                unit: text.cruise_unit(cruise.display()),
                color: cruise_color(cruise.mode.tone(), colors),
            },
            GaugeTile::ParkingBrake(state) => plain(text.parking_brake(*state).to_owned(), None),
            GaugeTile::Fuel(fuel) => Self::Fuel(*fuel),
            GaugeTile::Range(range) => plain(range.value.to_string(), Some(text.unit(range.unit))),
            GaugeTile::Satellites(satellites) => Self::Words(text.satellites_of(*satellites)),
        }
    }
}

const fn cruise_color(tone: CruiseTone, colors: &VehicleColors) -> Color {
    match tone {
        CruiseTone::Accent => colors.primary,
        CruiseTone::Muted => colors.on_surface_variant,
        CruiseTone::Plain => colors.on_surface,
    }
}

impl Gauge<'_> {
    pub(super) fn compose_tiles(
        &self,
        ui: &mut Ui,
        grid: &Grid,
        (position, shown): (Option<&ShownPosition>, &ShownVitals),
    ) {
        let tiles = shown.gauge_tiles();
        let slots = tiles.iter().map(Some).chain(repeat(None));
        let placed: Vec<_> = grid.cells(position.is_some()).zip(slots).collect();
        ui.row(Modifier::new().fill_max_height().gap(grid.gap), |ui| {
            for column in grid.columns_from_left(self.driver_side) {
                let tiles = Modifier::new()
                    .width(grid.cell.width)
                    .fill_max_height()
                    .gap(grid.gap);
                ui.column(tiles, |ui| {
                    for (cell, tile) in placed.iter().filter(|(cell, _)| cell.column == column) {
                        match tile {
                            Some(tile) => self.compose_tile(ui, *cell, tile, grid.height(1)),
                            None => ui.spacer(grid.cell.width, grid.height(1), Modifier::new()),
                        }
                    }
                    if let Some(position) = position.filter(|_| column == grid.passenger_side()) {
                        let size = Size::new(grid.cell.width, grid.height(ROWS - 1));
                        self.compose_position(ui, position, shown, size);
                    }
                });
            }
        });
    }

    fn compose_tile(&self, ui: &mut Ui, cell: Cell, tile: &GaugeTile, height: Dp) {
        let label = self.text.tile_label(tile);
        let content = TileContent::of(tile, self.text, &self.theme.colors);
        let part = Part::Tile {
            column: cell.column,
            row: cell.row,
        };
        let name = Modifier::new().accessible_name(self.text.tile_name(tile));
        self.compose_frame(ui, (part, height), label, |ui| {
            self.compose_content(ui, content, name);
        });
    }

    pub(super) fn compose_frame(
        &self,
        ui: &mut Ui,
        (part, height): (Part, Dp),
        label: &str,
        content: impl FnOnce(&mut Ui),
    ) {
        let (colors, typography) = (&self.theme.colors, &self.theme.typography);
        let frame = Modifier::new()
            .tag(part.tag())
            .fill_max_width()
            .height(height)
            .clip(CORNERS)
            .background(colors.raised)
            .padding(TILE_PADDING);
        let (style, color) = (typography.title_medium, colors.on_surface_variant);
        ui.column(frame, |ui| {
            compose_line(ui, label, style, color, Modifier::new());
            ui.space(Modifier::new());
            content(ui);
        });
    }

    fn compose_content(&self, ui: &mut Ui, content: TileContent<'_>, name: Modifier) {
        let colors = &self.theme.colors;
        match content {
            TileContent::Figures { value, unit, color } => {
                self.compose_figures(ui, (&value, color), unit, name);
            }
            TileContent::Words(words) => {
                let lines = name.max_lines(2);
                compose_text(ui, words, TILE_WORDS, colors.on_surface, lines);
            }
            TileContent::Fuel(fuel) => {
                let row = name
                    .fill_max_width()
                    .gap(FIGURES_TO_BAR)
                    .align_items(Align::Center);
                ui.row(row, |ui| {
                    let percent = fuel.percent().to_string();
                    let figures = (percent.as_str(), colors.on_surface);
                    self.compose_figures(
                        ui,
                        figures,
                        Some(self.text.words.percent),
                        Modifier::new(),
                    );
                    let bar = LevelBar {
                        share: fuel.share(),
                        fill: colors.on_surface,
                        track: colors.neutral_container,
                    };
                    let size = Size::new(FUEL_BAR_NARROWEST, FUEL_BAR);
                    compose_level_bar(ui, bar, size, Modifier::new().weight(1.0));
                });
            }
        }
    }

    fn compose_figures(
        &self,
        ui: &mut Ui,
        (value, color): (&str, Color),
        unit: Option<&str>,
        modifier: Modifier,
    ) {
        let figure = StyledLine {
            text: value,
            style: TILE_FIGURE,
            color,
        };
        let unit = unit.map(|text| StyledLine {
            text,
            style: self.theme.typography.title_medium,
            color: self.theme.colors.on_surface_variant,
        });
        compose_figure_and_unit(ui, figure, unit, modifier.gap(FIGURE_TO_UNIT));
    }
}
