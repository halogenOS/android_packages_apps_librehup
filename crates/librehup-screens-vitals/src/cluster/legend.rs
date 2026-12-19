// SPDX-License-Identifier: GPL-3.0-only
use lavashell_components::UiExt;
use lavashell_core::prelude::{Align, Color, Dp, Drawing, Modifier, Point, Rect, Size, Ui};
use librehup_screens_controls::compose_line;
use librehup_vitals_app::{Legend, ShownCruise, ShownSpeed};

use super::dials::{gps_caret, paint_cruise_mark};
use super::{FIGURE, Overlay};
use crate::part::Part;

const HALF_WIDTH: Dp = Dp::new(132.0);
const HEIGHT: Dp = Dp::new(46.0);
const BELOW_DIAL: Dp = Dp::new(70.0);
pub(super) const MARK: Size = Size::new(Dp::new(14.0), Dp::new(10.0));
const MARK_TO_LABEL: Dp = Dp::new(6.0);
const LABEL_TO_VALUE: Dp = Dp::new(2.0);
const MARK_CARET_SCALE: f64 = 1.1;

struct LegendPart {
    label: &'static str,
    name: String,
    value: String,
    color: Color,
}

impl Overlay<'_> {
    pub(super) fn compose_legend(&self, ui: &mut Ui, legend: Legend) {
        let dial = self.layout.speed_center();
        let drawn = Rect::new(
            dial.x - HALF_WIDTH,
            dial.y + BELOW_DIAL,
            HALF_WIDTH * 2.0,
            HEIGHT,
        );
        let row = (self.placed_scaled(drawn))
            .tag(Part::Legend.tag())
            .align_items(Align::Start);
        let both = legend.gps_speed.is_some() && legend.cruise.is_some();
        ui.row(row, |ui| {
            if !both {
                ui.space(Modifier::new());
            }
            if let Some(speed) = legend.gps_speed {
                self.compose_gps_speed(ui, speed);
            }
            if both {
                ui.space(Modifier::new());
            }
            if let Some(cruise) = legend.cruise {
                self.compose_cruise(ui, cruise);
            }
            if !both {
                ui.space(Modifier::new());
            }
        });
    }

    fn compose_gps_speed(&self, ui: &mut Ui, speed: ShownSpeed) {
        let part = LegendPart {
            label: self.text.words.gps_speed,
            name: self.text.gps_speed_name(speed.figure),
            value: speed.figure.value.to_string(),
            color: self.palette.ink,
        };
        let mark = self.palette.muted;
        self.compose_part(ui, part, move |drawing| {
            let tip = Point::new(Dp::new(7.0), Dp::new(9.0));
            let caret = gps_caret(tip, -90.0, MARK_CARET_SCALE);
            drawing.path(&caret, true, mark, None);
        });
    }

    fn compose_cruise(&self, ui: &mut Ui, cruise: ShownCruise) {
        let tones = self.palette.cruise(cruise.mode.tone());
        let part = LegendPart {
            label: self.text.words.cruise,
            name: self.text.cruise_name(cruise),
            value: self.text.cruise_value(cruise.display()),
            color: tones.value,
        };
        self.compose_part(ui, part, move |drawing| paint_cruise_mark(drawing, tones));
    }

    fn compose_part(
        &self,
        ui: &mut Ui,
        part: LegendPart,
        mark: impl Fn(&mut Drawing<'_>) + 'static,
    ) {
        let (label, muted) = (self.theme.typography.body_large, self.palette.muted);
        let column = Modifier::new()
            .gap(LABEL_TO_VALUE)
            .align_items(Align::Center)
            .accessible_name(part.name);
        ui.column(column, |ui| {
            let marked = Modifier::new()
                .gap(MARK_TO_LABEL)
                .align_items(Align::Center);
            ui.row(marked, |ui| {
                ui.canvas(MARK, Modifier::new(), mark);
                compose_line(ui, part.label, label, muted, Modifier::new());
            });
            compose_line(ui, part.value, FIGURE, part.color, Modifier::new());
        });
    }
}
