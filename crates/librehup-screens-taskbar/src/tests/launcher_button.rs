// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::{DrawCommand, Icon, Point, Segment};
use lavashell_lucide as lucide;

use super::{PLACEMENTS, Shown, TestError, TestResult, taskbar};
use crate::part::Part;
use crate::{BackButton, LauncherButton, TaskbarAction, TaskbarMode};

fn launcher_glyphs() -> Result<[(LauncherButton, &'static Icon, &'static str); 3], TestError> {
    Ok([
        (
            LauncherButton::ShowLauncher,
            lucide::LAYOUT_GRID_CIRCLES.icon()?,
            "All apps",
        ),
        (
            LauncherButton::HideLauncher,
            lucide::CIRCLE_CHEVRON_DOWN.icon()?,
            "Close all apps",
        ),
        (LauncherButton::ShowHome, lucide::CIRCLE.icon()?, "Home"),
    ])
}

fn outline_of(icon: &Icon) -> Vec<(Point, Vec<Segment>)> {
    (icon.paths.iter())
        .map(|path| (path.start, path.segments.to_vec()))
        .collect()
}

fn drawn_launcher_paths(
    shown: &Shown,
    glyphs: &[(LauncherButton, &'static Icon, &'static str); 3],
) -> Vec<(Point, Vec<Segment>)> {
    let outlines: Vec<_> = glyphs
        .iter()
        .flat_map(|(_, icon, _)| outline_of(icon))
        .collect();
    (shown.screen.commands().into_iter())
        .filter_map(|command| match command {
            DrawCommand::Path {
                start, segments, ..
            } => Some((start, segments.to_vec())),
            _ => None,
        })
        .filter(|path| outlines.contains(path))
        .collect()
}

#[test]
fn each_state_of_the_launcher_button_shows_its_glyph_and_name_and_sends_itself() -> TestResult {
    let glyphs = launcher_glyphs()?;
    for placement in PLACEMENTS {
        for (button, icon, name) in glyphs {
            let mut state = taskbar(None, BackButton::Hidden)?;
            if let TaskbarMode::Interactive { launcher, .. } = &mut state.mode {
                *launcher = button;
            }
            let mut shown = Shown::new(placement, state)?;

            assert_eq!(
                drawn_launcher_paths(&shown, &glyphs),
                outline_of(icon),
                "{button:?} {placement:?}"
            );
            let disc = shown.bounds(Part::LauncherDisc)?;
            let nodes = shown.screen.view().accessibility().nodes.values();
            let named =
                (nodes.filter(|node| node.bounds == disc)).find_map(|node| node.name.clone());
            assert_eq!(named.as_deref(), Some(name), "{button:?} {placement:?}");
            assert_eq!(
                shown.tap(Part::LauncherDisc)?,
                [TaskbarAction::Launcher(button)],
                "{button:?} {placement:?}"
            );
            assert_eq!(
                shown.tap(Part::Launcher)?,
                [TaskbarAction::Launcher(button)],
                "{button:?} {placement:?}"
            );
        }
    }
    Ok(())
}
