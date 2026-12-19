// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use lavashell_core::prelude::{Dp, InputEvent, Point};
use librehup_language::Language;
use librehup_screens_controls::motion::PIECE_SLIDE;
use librehup_screens_test_support::SupportError;

use super::{Shown, TestResult, idle};
use crate::part::Part;
use crate::words::Words;

#[test]
fn dialog_card_blocks_pointer_pass_through_while_scrim_closes_it() -> TestResult {
    let mut shown = Shown::new(idle())?;
    shown.tap_part(&Part::DiagnosticsOpen)?;
    shown.settle_dialog()?;

    let dialog = shown.screen.bounds(&Part::DiagnosticsDialog.tag())?;
    let Some(title_bounds) = shown.screen.text_bounds_inside("Diagnostics", dialog) else {
        panic!("dialog title should be drawn inside {dialog:?}");
    };
    let card_padding = Point::new(dialog.center().x, dialog.y + Dp::new(10.0));

    for non_interactive in [title_bounds.center(), card_padding] {
        shown.screen.tap_at(non_interactive);
        shown.screen.frame()?;
        assert!(
            shown.shows(&Part::DiagnosticsDialog),
            "mouse tap at {non_interactive:?} inside the dialog card must not dismiss the dialog"
        );
        assert!(shown.device_screen.has_open_dialog());

        shown.touch_tap_at(non_interactive)?;
        assert!(
            shown.shows(&Part::DiagnosticsDialog),
            "touch tap at {non_interactive:?} inside the dialog card must not dismiss the dialog"
        );
        assert!(shown.device_screen.has_open_dialog());
    }

    let above_card = Point::new(dialog.center().x, dialog.y - Dp::new(8.0));
    shown.touch_tap_at(above_card)?;
    assert!(!shown.shows(&Part::DiagnosticsDialog));
    assert!(!shown.device_screen.has_open_dialog());
    shown.settle_dialog()?;

    shown.tap_part(&Part::DiagnosticsOpen)?;
    shown.settle_dialog()?;
    let dialog = shown.screen.bounds(&Part::DiagnosticsDialog.tag())?;
    let above_card = Point::new(dialog.center().x, dialog.y - Dp::new(8.0));
    shown.screen.tap_at(above_card);
    shown.screen.frame()?;
    assert!(!shown.shows(&Part::DiagnosticsDialog));
    assert!(!shown.device_screen.has_open_dialog());
    Ok(())
}

#[test]
fn dialogs_animate_smoothly_on_enter_and_exit_and_settle_cleanly() -> TestResult {
    let mut shown = Shown::new(idle())?;
    shown.screen.frame()?;
    shown.screen.settle(Duration::ZERO)?;
    let words = Words::of(Language::En);

    for (open, dialog, close, unique_text) in [
        (
            Part::DiagnosticsOpen,
            Part::DiagnosticsDialog,
            Part::DiagnosticsClose,
            words.diagnostics_title,
        ),
        (
            Part::AboutLink,
            Part::AboutDialog,
            Part::AboutClose,
            words.about_librehup,
        ),
    ] {
        shown.touch_tap_part(&open)?;
        let entering = shown.screen.bounds(&dialog.tag())?;
        assert!(
            matches!(
                shown.screen.settle(Duration::ZERO),
                Err(SupportError::StillMoving { .. })
            ),
            "{dialog:?}: dialog should animate on enter"
        );
        shown.settle_dialog()?;
        let settled = shown.screen.bounds(&dialog.tag())?;
        assert!(
            entering.width < settled.width && entering.height < settled.height,
            "{dialog:?}: entering dialog ({entering:?}) should scale up toward settled bounds ({settled:?})"
        );
        assert!(
            (entering.center().x - settled.center().x).get().abs() < 1e-6,
            "{dialog:?}: dialog should scale around its own horizontal center"
        );
        assert!(
            entering.center().y > settled.center().y
                && entering.center().y <= settled.center().y + PIECE_SLIDE + Dp::new(1e-6),
            "{dialog:?}: entering dialog should slide upward by PIECE_SLIDE without screen-center drift"
        );

        shown.touch_tap_part(&close)?;
        shown.screen.input(InputEvent::Leave);
        assert!(!shown.shows(&dialog));
        assert!(
            shown.shows_drawn_text(unique_text),
            "{dialog:?}: exiting dialog should stay painted while fading out"
        );
        assert!(
            matches!(
                shown.screen.settle(Duration::ZERO),
                Err(SupportError::StillMoving { .. })
            ),
            "{dialog:?}: dialog should animate on exit"
        );
        shown.settle_dialog()?;
        assert!(
            !shown.shows_drawn_text(unique_text),
            "{dialog:?}: exiting dialog should leave the scene once settled"
        );
    }
    Ok(())
}
