// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::Color;
use librehup_screens_controls::STATE_CHANGE;
use librehup_vehicle_apps::DriverSide;

use super::{Shown, TestError, TestResult, WIDE, cruising, dark_theme};
use crate::part::Part;

fn assert_follows_the_pointer(shown: &mut Shown, part: Part, ink: Color) -> TestResult {
    let layers = shown.screen.ink_layers(&part.tag(), ink, STATE_CHANGE)?;
    assert!(layers.follow_the_pointer(), "{part:?}: {layers:?}");
    Ok(())
}

#[test]
fn the_corner_buttons_lie_under_their_glyph_colour_while_hovered_or_touched() -> TestResult {
    let mut shown = Shown::new(cruising()?, WIDE, DriverSide::Left)?;
    let switch = shown.card_switch.clone().ok_or(TestError::NoCard)?;
    let colors = dark_theme().colors;
    assert_follows_the_pointer(&mut shown, Part::ViewSwitch, colors.on_surface)?;

    assert!(!switch.is_on_home());
    assert_follows_the_pointer(&mut shown, Part::CardSwitch, colors.on_surface)?;
    assert!(switch.is_on_home());
    assert_follows_the_pointer(&mut shown, Part::CardSwitch, colors.on_primary)
}
