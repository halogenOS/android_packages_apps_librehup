// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_lucide as lucide;
use librehup_screens_test_support::icon_outlines;
use librehup_settings_core::{Side, TaskbarEdge};

use super::{PLACEMENTS, Shown, TestResult, VEHICLE, taskbar};
use crate::metrics::{MARGIN, THICKNESS};
use crate::part::Part;
use crate::{BackButton, TaskbarMode, TaskbarState};

fn locked_state(label: &str) -> Result<TaskbarState<&'static str>, super::TestError> {
    let base = taskbar(None, BackButton::Hidden)?;
    Ok(TaskbarState {
        mode: TaskbarMode::Locked {
            label: label.to_owned(),
        },
        ..base
    })
}

#[test]
fn locked_taskbar_hides_controls_stays_floating_and_shows_read_only_lock_and_status() -> TestResult
{
    let lock_icon = lucide::LOCK_KEYHOLE.icon()?;
    let expected_outline = icon_outlines(lock_icon);
    let label_text = "Session Gate";

    for placement in PLACEMENTS {
        let mut shown = Shown::new(placement, locked_state(label_text)?)?;

        assert!(!shown.composes(Part::Launcher), "{placement:?}");
        assert!(!shown.composes(Part::LauncherDisc), "{placement:?}");
        assert!(!shown.composes(Part::Back), "{placement:?}");
        assert!(!shown.composes(Part::BackDisc), "{placement:?}");
        assert!(!shown.composes(Part::HomeSlots), "{placement:?}");
        assert!(!shown.composes(Part::MediaWell), "{placement:?}");

        assert!(shown.composes(Part::LockIndicator), "{placement:?}");
        assert!(shown.composes(Part::LockDisc), "{placement:?}");
        assert!(shown.composes(Part::Status), "{placement:?}");
        assert!(shown.composes(Part::Battery), "{placement:?}");

        let island = shown.bounds(Part::Island)?;
        match placement.0 {
            TaskbarEdge::Bottom => {
                assert_eq!(island.x, MARGIN, "{placement:?}");
                assert_eq!(island.y, MARGIN, "{placement:?}");
                assert_eq!(island.width, VEHICLE.width - MARGIN * 2.0, "{placement:?}");
                assert_eq!(island.height, THICKNESS, "{placement:?}");
                assert!(shown.composes(Part::LockLabel), "{placement:?}");

                let disc = shown.bounds(Part::LockDisc)?;
                let label = shown.bounds(Part::LockLabel)?;
                let status = shown.bounds(Part::Status)?;
                match placement.1 {
                    Side::Left => {
                        assert!(disc.x < label.x, "{placement:?}");
                        assert!(label.x < status.x, "{placement:?}");
                    }
                    Side::Right => {
                        assert!(status.x < label.x, "{placement:?}");
                        assert!(label.x < disc.x, "{placement:?}");
                    }
                }
            }
            TaskbarEdge::Side => {
                assert_eq!(island.width, THICKNESS, "{placement:?}");
                assert_eq!(island.y, MARGIN, "{placement:?}");
                assert_eq!(
                    island.height,
                    VEHICLE.height - MARGIN * 2.0,
                    "{placement:?}"
                );
                assert!(!shown.composes(Part::LockLabel), "{placement:?}");
            }
        }

        assert_eq!(
            shown.screen.drawn_icon_paths(lock_icon),
            expected_outline,
            "{placement:?}"
        );
        let indicator_bounds = shown.bounds(Part::LockIndicator)?;
        let indicator_name = shown
            .screen
            .view()
            .accessibility()
            .nodes
            .values()
            .filter(|node| node.bounds == indicator_bounds)
            .find_map(|node| node.name.clone());
        assert_eq!(indicator_name.as_deref(), Some(label_text), "{placement:?}");

        assert_eq!(shown.tap(Part::LockDisc)?, [], "{placement:?}");
        assert_eq!(shown.tap(Part::LockIndicator)?, [], "{placement:?}");
    }
    Ok(())
}

#[test]
fn locked_taskbar_with_empty_label_omits_label_and_keeps_read_only_disc() -> TestResult {
    let shown = Shown::new((TaskbarEdge::Bottom, Side::Left), locked_state("")?)?;

    assert!(shown.composes(Part::LockIndicator));
    assert!(shown.composes(Part::LockDisc));
    assert!(!shown.composes(Part::LockLabel));
    assert!(shown.composes(Part::Status));
    Ok(())
}
