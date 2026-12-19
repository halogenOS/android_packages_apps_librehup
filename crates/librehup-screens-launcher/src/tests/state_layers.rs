// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::ColorScheme;
use librehup_screens_controls::STATE_CHANGE;
use librehup_vehicle_apps::DriverSide;

use super::{Shown, TestResult};
use crate::Part;

#[test]
fn every_app_lies_under_the_text_colour_while_hovered_or_touched_and_rests_after() -> TestResult {
    for color_scheme in [ColorScheme::Light, ColorScheme::Dark] {
        let mut shown = Shown::in_scheme(DriverSide::Left, color_scheme)?;
        let ink = shown.theme.colors.on_surface;
        for (id, name) in shown.ids.clone() {
            let tag = Part::App(id).tag();
            let layers = shown.screen.ink_layers(&tag, ink, STATE_CHANGE)?;
            assert!(
                layers.follow_the_pointer(),
                "{name} {color_scheme:?}: {layers:?}"
            );
        }
    }
    Ok(())
}
