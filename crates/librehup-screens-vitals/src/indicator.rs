// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::{Dp, Modifier, Ui};
use librehup_screens_controls::{compose_centered, compose_icon, compose_line};
use librehup_screens_theme::VehicleTheme;
use librehup_vitals_app::Indicator;

use crate::copy::VitalsText;
use crate::icons::VitalsIcons;
use crate::metrics::{CORNERS, GEAR_BOX, GEAR_MARK};
use crate::part::Part;

const BRAKE_LIGHT: Dp = Dp::new(33.6);

pub(crate) fn compose_gear_box(
    ui: &mut Ui,
    (theme, text): (&VehicleTheme, &VitalsText),
    icons: &VitalsIcons,
    indicator: Indicator,
) {
    let colors = theme.colors;
    let gear_box = Modifier::new()
        .tag(Part::GearBox.tag())
        .size(GEAR_BOX, GEAR_BOX)
        .clip(CORNERS)
        .background(colors.surface)
        .accessible_name(text.indicator_name(indicator));
    compose_centered(ui, gear_box, |ui| match indicator {
        Indicator::Gear(gear) => {
            let mark = text.gear_mark(gear);
            compose_line(ui, mark, GEAR_MARK, colors.on_surface, Modifier::new());
        }
        Indicator::ParkingBrake => {
            let glyph = icons.parking_brake;
            compose_icon(ui, glyph, BRAKE_LIGHT, colors.danger, Modifier::new());
        }
    });
}
