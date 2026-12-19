// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::{Color, ColorScheme};
use librehup_screens_controls::STATE_CHANGE;
use librehup_screens_theme::VehicleColors;
use librehup_settings_core::TaskbarEdge;

use super::{EVERY_KEY, PLACEMENTS, Shown, TestResult, playing, taskbar};
use crate::BackButton;
use crate::part::Part;

#[derive(Clone, Copy, Debug)]
struct Control {
    part: Part,
    surface: Option<Part>,
    ink: fn(&VehicleColors) -> Color,
}

const LAUNCHER: Control = Control {
    part: Part::Launcher,
    surface: Some(Part::LauncherDisc),
    ink: |colors| colors.on_surface,
};

const BACK: Control = Control {
    part: Part::Back,
    surface: Some(Part::BackDisc),
    ink: |colors| colors.on_primary,
};

const MEDIA_APP: Control = Control {
    part: Part::MediaApp,
    surface: None,
    ink: |colors| colors.on_surface,
};

const PREVIOUS: Control = Control {
    part: Part::Previous,
    surface: None,
    ink: |colors| colors.on_surface,
};

const PLAY_PAUSE: Control = Control {
    part: Part::PlayPause,
    surface: Some(Part::PlayPill),
    ink: |colors| colors.on_primary,
};

const NEXT: Control = Control {
    part: Part::Next,
    surface: None,
    ink: |colors| colors.on_surface,
};

const BAR_CONTROLS: [Control; 6] = [LAUNCHER, BACK, MEDIA_APP, PREVIOUS, PLAY_PAUSE, NEXT];

const RAIL_CONTROLS: [Control; 4] = [LAUNCHER, BACK, MEDIA_APP, PLAY_PAUSE];

fn for_every_control(mut check: impl FnMut(&mut Shown, Control) -> TestResult) -> TestResult {
    for color_scheme in [ColorScheme::Light, ColorScheme::Dark] {
        for placement in PLACEMENTS {
            let state = taskbar(playing(&EVERY_KEY), BackButton::Shown)?;
            let mut shown = Shown::in_scheme(placement, state, color_scheme)?;
            let controls: &[Control] = match placement.0 {
                TaskbarEdge::Bottom => &BAR_CONTROLS,
                TaskbarEdge::Side => &RAIL_CONTROLS,
            };
            for &control in controls {
                check(&mut shown, control)?;
            }
        }
    }
    Ok(())
}

#[test]
fn every_button_lies_visibly_under_its_ink_while_hovered_or_touched_and_rests_after() -> TestResult
{
    for_every_control(|shown, control| {
        let ink = (control.ink)(&shown.theme.colors);
        let layers = (shown.screen).ink_layers(&control.part.tag(), ink, STATE_CHANGE)?;
        assert!(layers.follow_the_pointer(), "{control:?}: {layers:?}");
        Ok(())
    })
}

#[test]
fn the_layer_of_a_disc_or_the_pill_lies_on_it_and_shrinks_with_it_while_touched() -> TestResult {
    for_every_control(|shown, control| {
        let Some(surface) = control.surface else {
            return Ok(());
        };
        let ink = (control.ink)(&shown.theme.colors);
        let layers = (shown.screen).ink_layers(&control.part.tag(), ink, STATE_CHANGE)?;
        assert!(layers.lie_on_their_surface(), "{control:?}: {layers:?}");
        let drawn = layers.hovered.and_then(|layer| layer.surface);
        let painted = drawn.map(|fill| fill.outline.rect);
        assert_eq!(painted, Some(shown.bounds(surface)?), "{control:?}");
        assert!(
            layers.shrink_their_surface_while_touched(),
            "{control:?}: {layers:?}"
        );
        Ok(())
    })
}
