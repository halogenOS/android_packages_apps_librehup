// SPDX-License-Identifier: GPL-3.0-only
mod grid;
mod tiles;

use lavashell_components::UiExt;
use lavashell_core::prelude::{Align, Color, Dp, Icon, IconStyle, Modifier, Rect, Size, Sp, Ui};
use librehup_screens_controls::{compose_icon, compose_line};
use librehup_screens_theme::{TypeStyle, VehicleTheme};
use librehup_vehicle_apps::DriverSide;
use librehup_vitals_app::{CoordinateFormat, ShownPosition, ShownSpeed, ShownVitals};

use self::grid::Grid;
use crate::copy::VitalsText;
use crate::icons::VitalsIcons;
use crate::indicator::compose_gear_box;
use crate::metrics::{
    COORDINATE, COORDINATES_TO_DETAILS, CORNERS, DETAIL_GAP, DETAIL_GLYPH, GEAR_BOX,
    GLYPH_TO_DETAIL, NARROW_COORDINATE, PANEL_PADDING_X, PANEL_PADDING_Y, POSITION_COMPACT, SPEED,
    SPEED_TO_GEAR, SPEED_WIDTH,
};
use crate::part::Part;
use crate::polar::paint_turned;

pub(crate) struct Gauge<'a> {
    pub theme: &'a VehicleTheme,
    pub text: &'a VitalsText,
    pub icons: &'a VitalsIcons,
    pub coordinates: &'a CoordinateFormat,
    pub driver_side: DriverSide,
}

fn speed_style(width: Dp) -> TypeStyle {
    let room = width - PANEL_PADDING_X * 2.0 - GEAR_BOX - SPEED_TO_GEAR;
    let size = (room.get() / SPEED_WIDTH).min(SPEED.size.get());
    TypeStyle {
        size: Sp::new(size),
        ..SPEED
    }
}

impl Gauge<'_> {
    pub(crate) fn compose(&self, ui: &mut Ui, shown: &ShownVitals, room: Size) {
        let gap = self.theme.spacing.gap;
        let grid = Grid::of(room, gap, shown.shows_speed_panel());
        let fits = grid.fits_position(shown.gauge_tiles().len());
        let position = shown.position.as_ref().filter(|_| fits);
        let view = Modifier::new().fill_max_width().fill_max_height().gap(gap);
        let parts = self
            .driver_side
            .left_to_right(vec![ViewPart::Panel, ViewPart::Tiles]);
        ui.row(view, |ui| {
            for part in parts {
                match part {
                    ViewPart::Panel => {
                        if let Some(width) = grid.panel {
                            self.compose_panel(ui, shown, width);
                        }
                    }
                    ViewPart::Tiles => {
                        self.compose_tiles(ui, &grid, (position, shown));
                    }
                }
            }
        });
    }

    fn compose_panel(&self, ui: &mut Ui, shown: &ShownVitals, width: Dp) {
        let (colors, typography) = (&self.theme.colors, &self.theme.typography);
        let panel = Modifier::new()
            .tag(Part::Panel.tag())
            .width(width)
            .fill_max_height()
            .clip(CORNERS)
            .background(colors.raised)
            .padding_xy(PANEL_PADDING_X, PANEL_PADDING_Y);
        let label = (typography.title_medium, colors.on_surface_variant);
        ui.column(panel, |ui| {
            if shown.speed.is_some() {
                compose_line(ui, self.text.words.speed, label.0, label.1, Modifier::new());
            }
            ui.space(Modifier::new());
            let speed_and_gear = Modifier::new().fill_max_width().align_items(Align::Center);
            ui.row(speed_and_gear, |ui| {
                if let Some(speed) = shown.speed {
                    self.compose_speed(ui, speed, speed_style(width));
                }
                ui.space(Modifier::new());
                if let Some(indicator) = shown.indicator {
                    compose_gear_box(ui, (self.theme, self.text), self.icons, indicator);
                }
            });
            ui.space(Modifier::new());
        });
    }

    fn compose_speed(&self, ui: &mut Ui, speed: ShownSpeed, style: TypeStyle) {
        let (colors, typography) = (&self.theme.colors, &self.theme.typography);
        let name = self.text.speed_name(speed.figure);
        ui.column(Modifier::new().accessible_name(name), |ui| {
            let value = speed.figure.value.to_string();
            compose_line(ui, value, style, colors.on_surface, Modifier::new());
            let unit = self.text.unit(speed.figure.unit);
            let unit_style = (typography.control, colors.on_surface_variant);
            compose_line(ui, unit, unit_style.0, unit_style.1, Modifier::new());
        });
    }

    fn compose_position(
        &self,
        ui: &mut Ui,
        position: &ShownPosition,
        shown: &ShownVitals,
        size: Size,
    ) {
        let coordinate = if size.width < POSITION_COMPACT {
            NARROW_COORDINATE
        } else {
            COORDINATE
        };
        let ink = self.theme.colors.on_surface;
        let decimals = (
            self.coordinates.format(&position.latitude),
            self.coordinates.format(&position.longitude),
        );
        let latitude = self.text.coordinate(&decimals.0);
        let longitude = self.text.coordinate(&decimals.1);
        let frame = (Part::Position, size.height);
        self.compose_frame(ui, frame, self.text.words.position, |ui| {
            ui.column(Modifier::new().gap(COORDINATES_TO_DETAILS), |ui| {
                let name = self.text.position_name(&decimals.0, &decimals.1);
                ui.column(Modifier::new().accessible_name(name), |ui| {
                    compose_line(ui, &latitude, coordinate, ink, Modifier::new());
                    compose_line(ui, &longitude, coordinate, ink, Modifier::new());
                });
                ui.column(Modifier::new().gap(DETAIL_GAP), |ui| {
                    self.compose_details(ui, position, shown);
                });
            });
        });
    }

    fn compose_details(&self, ui: &mut Ui, position: &ShownPosition, shown: &ShownVitals) {
        let (colors, typography) = (&self.theme.colors, &self.theme.typography);
        let (icons, muted) = (self.icons, colors.on_surface_variant);
        if let Some(accuracy) = position.accuracy {
            let name = Modifier::new().accessible_name(self.text.accuracy_name(accuracy));
            let style = (typography.title_medium, colors.on_surface);
            compose_line(ui, self.text.accuracy(accuracy), style.0, style.1, name);
        }
        if let Some(altitude) = shown.altitude {
            let glyph = |ui: &mut Ui| {
                compose_icon(ui, icons.altitude, DETAIL_GLYPH, muted, Modifier::new());
            };
            let line = (
                self.text.length(altitude),
                self.text.altitude_name(altitude),
            );
            self.compose_marked(ui, glyph, line);
        }
        if let Some(heading) = shown.heading {
            let glyph = |ui: &mut Ui| {
                compose_turned_glyph(ui, icons.heading, heading.degrees.get(), muted);
            };
            let line = (self.text.heading(heading), self.text.heading_name(heading));
            self.compose_marked(ui, glyph, line);
        }
    }

    fn compose_marked(
        &self,
        ui: &mut Ui,
        glyph: impl FnOnce(&mut Ui),
        (value, name): (String, String),
    ) {
        let (colors, typography) = (&self.theme.colors, &self.theme.typography);
        let line = Modifier::new()
            .gap(GLYPH_TO_DETAIL)
            .align_items(Align::Center)
            .accessible_name(name);
        ui.row(line, |ui| {
            glyph(ui);
            let style = (typography.title_medium, colors.on_surface);
            compose_line(ui, value, style.0, style.1, Modifier::new());
        });
    }
}

enum ViewPart {
    Panel,
    Tiles,
}

fn compose_turned_glyph(ui: &mut Ui, glyph: &'static Icon, degrees: f64, color: Color) {
    let side = DETAIL_GLYPH;
    ui.canvas(Size::new(side, side), Modifier::new(), move |drawing| {
        let half = side / 2.0;
        let middle = Rect::from_size(drawing.size()).center();
        paint_turned(drawing, middle, degrees, |drawing| {
            drawing.icon(
                glyph,
                Rect::new(-half, -half, side, side),
                color,
                IconStyle::Outlined,
            );
        });
    });
}
