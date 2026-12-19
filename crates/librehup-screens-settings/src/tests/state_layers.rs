// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::{ColorScheme, Insets};
use librehup_screens_controls::STATE_CHANGE;
use librehup_settings_core::{DisplaySetting, DisplaySettings};

use super::{Shown, TALL, TestResult, bottom};
use crate::choice::ChoiceOption;
use crate::part::Part;

#[test]
fn every_option_lies_under_its_label_colour_while_hovered_or_touched_and_rests_after() -> TestResult
{
    let display = DisplaySettings::default();
    for color_scheme in [ColorScheme::Light, ColorScheme::Dark] {
        let mut shown = Shown::in_scheme(Insets::default(), TALL, color_scheme)?;
        let colors = shown.theme.colors;
        for setting in DisplaySetting::ranked() {
            for option in setting.values() {
                if bottom(shown.bounds(&Part::Option(ChoiceOption::Display(option)))?)
                    > bottom(shown.bounds(&Part::Rows)?)
                {
                    shown.scroll_rows_to_end()?;
                }
                let ink = if display.value_of(setting) == option {
                    colors.on_primary
                } else {
                    colors.on_surface_variant
                };
                let tag = Part::Option(ChoiceOption::Display(option)).tag();
                let layers = shown.screen.ink_layers(&tag, ink, STATE_CHANGE)?;
                assert!(
                    layers.follow_the_pointer(),
                    "{option:?} {color_scheme:?}: {layers:?}"
                );
            }
        }
    }
    Ok(())
}
