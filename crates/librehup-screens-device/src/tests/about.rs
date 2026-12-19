// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::{
    Density, Dp, LayoutDirection, Point, Rect, Role, Size, TextScaling, Viewport,
};
use librehup_language::Language;
use librehup_screens_test_support::encloses;

use super::{SWIPE_FLING, Shown, TestError, TestResult};
use crate::metrics::{PANEL_TOP, SHORTEST_OVERVIEW};
use crate::part::Part;
use crate::{Connecting, Connection, DeviceAction, IdleSurroundings};

const ENGLISH_TITLE: &str = "What is librehup?";

const ENGLISH_TEXT: &str = "librehup is a free/open-source head unit projector that connects to \
your vehicle. It brings a driving interface to the in-vehicle display so you can use your favorite \
apps and media on the road. Stay focused on driving and obey local traffic laws — using a display \
while driving may be restricted where you live. To the extent permitted by law, the authors of \
librehup are not liable for any damage to your vehicle, your belongings, or anyone in the vehicle.";

const GERMAN_TITLE: &str = "Was ist librehup?";

const GERMAN_TEXT: &str = "librehup ist freie und quelloffene Software zur Projektion auf das \
Infotainment-System deines Fahrzeugs. Sie bringt eine Oberfläche für unterwegs auf das \
Fahrzeugdisplay, damit du deine Apps und Medien nutzen kannst. Bleib aufmerksam im \
Straßenverkehr und beachte die geltenden Gesetze – die Bedienung eines Displays während der \
Fahrt kann je nach Land eingeschränkt sein. Soweit gesetzlich zulässig, haften die Autoren von \
librehup nicht für Schäden an deinem Fahrzeug, deinem Eigentum oder an Personen im Fahrzeug.";

fn idle() -> Connection {
    Connection::NotConnected(IdleSurroundings::default())
}

#[test]
fn the_link_of_the_idle_screen_opens_the_dialog_about_librehup() -> TestResult {
    let mut shown = Shown::new(idle())?;
    assert!(shown.shows_text(ENGLISH_TITLE));
    assert!(!shown.shows(&Part::AboutDialog));
    assert!(!shown.shows_text(ENGLISH_TEXT));

    shown.tap_part(&Part::AboutLink)?;

    assert!(shown.shows(&Part::AboutDialog));
    assert!(shown.shows(&Part::AboutClose));
    assert!(shown.shows_text(ENGLISH_TEXT));
    assert!(shown.sent.borrow().is_empty());
    Ok(())
}

#[test]
fn the_close_button_dismisses_the_dialog_about_librehup() -> TestResult {
    let mut shown = Shown::new(idle())?;
    shown.tap_part(&Part::AboutLink)?;

    shown.tap_part(&Part::AboutClose)?;

    assert!(!shown.shows(&Part::AboutDialog));
    assert!(!shown.shows(&Part::AboutClose));
    assert!(!shown.shows_text(ENGLISH_TEXT));
    assert!(shown.shows(&Part::AboutLink));
    assert!(shown.sent.borrow().is_empty());
    Ok(())
}

#[test]
fn the_dialog_about_librehup_opens_again_after_it_was_closed() -> TestResult {
    let mut shown = Shown::new(idle())?;
    shown.tap_part(&Part::AboutLink)?;
    shown.tap_part(&Part::AboutClose)?;

    shown.tap_part(&Part::AboutLink)?;

    assert!(shown.shows(&Part::AboutDialog));
    assert!(shown.shows_text(ENGLISH_TEXT));
    Ok(())
}

#[test]
fn the_dialog_about_librehup_reads_in_german() -> TestResult {
    let mut shown = Shown::scaled(idle(), TextScaling::default(), Language::De)?;
    assert!(shown.shows_text(GERMAN_TITLE));

    shown.tap_part(&Part::AboutLink)?;

    assert!(shown.shows_text(GERMAN_TEXT));
    assert!(shown.shows_text("Schließen"));
    shown.tap_part(&Part::AboutClose)?;
    assert!(!shown.shows(&Part::AboutDialog));
    Ok(())
}

#[test]
fn a_tap_on_a_control_behind_the_dialog_about_librehup_only_closes_the_dialog() -> TestResult {
    let mut shown = Shown::new(idle())?;
    let connect = Part::Control(DeviceAction::ConnectWirelessly);
    let behind = shown.screen.bounds(&connect.tag())?;
    shown.tap_part(&Part::AboutLink)?;

    shown.screen.tap_at(behind.center());
    shown.screen.frame()?;

    assert!(shown.sent.borrow().is_empty());
    assert!(!shown.shows(&Part::AboutDialog));
    Ok(())
}

#[test]
fn only_the_idle_screen_offers_the_link_about_librehup() -> TestResult {
    let shown = Shown::new(Connection::Connecting(Connecting::usb()))?;
    assert!(!shown.shows(&Part::AboutLink));
    assert!(!shown.shows_text(ENGLISH_TITLE));
    Ok(())
}

#[test]
fn the_dialog_about_librehup_and_its_close_button_stay_on_a_narrow_device_at_double_text_size()
-> TestResult {
    let narrow = Size::new(Dp::new(320.0), Dp::new(640.0));
    let doubled = TextScaling::linear(2.0).ok_or(TestError::Scaling)?;
    for language in Language::ALL {
        let mut shown = Shown::scaled(idle(), doubled.clone(), language)?;
        shown
            .screen
            .set_viewport(Viewport::new(narrow, Density::ONE));
        shown.screen.frame()?;
        shown.tap_part(&Part::AboutLink)?;
        shown.settle_dialog()?;

        let dialog = shown.screen.bounds(&Part::AboutDialog.tag())?;
        let close = shown.screen.bounds(&Part::AboutClose.tag())?;

        assert!(
            encloses(Rect::from_size(narrow), dialog),
            "{language:?} {dialog:?}"
        );
        assert!(encloses(dialog, close), "{language:?} {close:?} {dialog:?}");
    }
    Ok(())
}

#[test]
fn leaving_the_idle_screen_closes_the_dialog_about_librehup_for_good() -> TestResult {
    let mut shown = Shown::new(idle())?;
    shown.tap_part(&Part::AboutLink)?;

    shown
        .state
        .update(|device| device.connection = Connection::Connecting(Connecting::usb()));
    shown.screen.frame()?;
    assert!(!shown.shows(&Part::AboutDialog));
    shown.state.update(|device| device.connection = idle());
    shown.screen.frame()?;

    assert!(!shown.shows(&Part::AboutDialog));
    assert!(shown.shows(&Part::AboutLink));
    Ok(())
}

#[test]
fn a_tap_beside_the_dialog_about_librehup_closes_it() -> TestResult {
    let mut shown = Shown::new(idle())?;
    shown.tap_part(&Part::AboutLink)?;
    shown.settle_dialog()?;
    let dialog = shown.screen.bounds(&Part::AboutDialog.tag())?;

    shown.screen.tap_at(dialog.center());
    shown.screen.frame()?;
    assert!(shown.shows(&Part::AboutDialog));
    let above = Point::new(dialog.center().x, dialog.y - Dp::new(8.0));
    shown.screen.tap_at(above);
    shown.screen.frame()?;

    assert!(!shown.shows(&Part::AboutDialog));
    assert!(shown.sent.borrow().is_empty());
    Ok(())
}

#[test]
fn the_dialog_about_librehup_is_named_by_its_title() -> TestResult {
    let mut shown = Shown::new(idle())?;
    shown.tap_part(&Part::AboutLink)?;

    let dialogs: Vec<_> = (shown.screen.view().accessibility().nodes.values())
        .filter(|node| node.role == Role::Dialog)
        .map(|node| node.name.clone())
        .collect();

    assert_eq!(dialogs, [Some(ENGLISH_TITLE.to_owned())]);
    Ok(())
}

#[test]
fn the_link_about_librehup_sits_as_far_from_the_start_edge_from_either_side() -> TestResult {
    let from_start = |direction| -> Result<Dp, TestError> {
        let shown = Shown::directed(idle(), direction)?;
        let panel = shown.screen.bounds(&Part::Panel.tag())?;
        let link = shown.screen.bounds(&Part::AboutLink.tag())?;
        Ok(match direction {
            LayoutDirection::LeftToRight => link.x - panel.x,
            LayoutDirection::RightToLeft => (panel.x + panel.width) - (link.x + link.width),
        })
    };

    assert_eq!(
        from_start(LayoutDirection::RightToLeft)?,
        from_start(LayoutDirection::LeftToRight)?
    );
    Ok(())
}

#[test]
fn the_idle_screen_scrolls_to_its_whole_overview_on_a_narrow_device_at_double_text_size()
-> TestResult {
    let narrow = Size::new(Dp::new(320.0), Dp::new(640.0));
    let doubled = TextScaling::linear(2.0).ok_or(TestError::Scaling)?;
    for language in Language::ALL {
        let mut shown = Shown::scaled(idle(), doubled.clone(), language)?;
        shown
            .screen
            .set_viewport(Viewport::new(narrow, Density::ONE));
        shown.screen.frame()?;
        let panel = shown.screen.bounds(&Part::Panel.tag())?;
        let middle = panel.center();
        let lifted = Point::new(middle.x, panel.y + PANEL_TOP);

        while !encloses(panel, shown.screen.bounds(&Part::Overview.tag())?) {
            let before = shown.screen.bounds(&Part::Overview.tag())?;
            shown.screen.swipe(middle, lifted)?;
            shown.screen.come_to_rest(SWIPE_FLING)?;
            let after = shown.screen.bounds(&Part::Overview.tag())?;
            assert!(
                after.y < before.y,
                "{language:?}: a swipe left the panel in place"
            );
        }

        let overview = shown.screen.bounds(&Part::Overview.tag())?;
        assert!(
            overview.height >= SHORTEST_OVERVIEW,
            "{language:?} {overview:?}"
        );
    }
    Ok(())
}
