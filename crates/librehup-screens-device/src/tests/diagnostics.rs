// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::{
    Density, Dp, LayoutDirection, Point, Rect, Role, Size, TextScaling, Viewport,
};
use librehup_language::Language;
use librehup_screens_test_support::encloses;

use super::{Shown, TestError, TestResult};
use crate::part::Part;
use crate::{Connecting, Connection, DeviceAction, IdleSurroundings, SafeModeStatus};

const ENGLISH_TITLE: &str = "Diagnostics";
const ENGLISH_BODY: &str =
    "Export recent librehup logs as a ZIP archive to attach to a bug report.";
const ENGLISH_SHARE: &str = "Share saved logs";
const ENGLISH_SAFE_MODE: &str = "Connect in safe mode";
const ENGLISH_EXIT_SAFE_MODE: &str = "Exit safe mode";
const ENGLISH_SAFE_MODE_ACTIVE: &str = "Safe mode is active until turned off.";
const ENGLISH_SAFE_MODE_SESSION: &str = "Safe mode is active for this session.";

const GERMAN_TITLE: &str = "Diagnose";
const GERMAN_BODY: &str =
    "Exportiere aktuelle Protokolle von librehup als ZIP-Archiv für Fehlerberichte.";
const GERMAN_SHARE: &str = "Gespeicherte Protokolle teilen";
const GERMAN_SAFE_MODE: &str = "Im abgesicherten Modus verbinden";
const GERMAN_EXIT_SAFE_MODE: &str = "Abgesicherten Modus beenden";
const GERMAN_SAFE_MODE_ACTIVE: &str =
    "Der abgesicherte Modus bleibt aktiv, bis er deaktiviert wird.";
const GERMAN_SAFE_MODE_SESSION: &str = "Der abgesicherte Modus ist für diese Sitzung aktiv.";

fn idle() -> Connection {
    Connection::NotConnected(IdleSurroundings::default())
}

fn shows_text_node(shown: &Shown, text: &str) -> bool {
    (shown.screen.view().accessibility().nodes.values())
        .any(|node| node.role == Role::Text && node.name.as_deref() == Some(text))
}

#[test]
fn opening_and_closing_the_diagnostics_dialog_via_button_and_scrim() -> TestResult {
    let mut shown = Shown::new(idle())?;
    assert!(shown.shows(&Part::DiagnosticsOpen));
    assert!(!shown.shows(&Part::DiagnosticsDialog));
    assert!(!shows_text_node(&shown, ENGLISH_TITLE));

    shown.tap_part(&Part::DiagnosticsOpen)?;

    assert!(shown.shows(&Part::DiagnosticsDialog));
    assert!(shown.shows(&Part::DiagnosticsClose));
    assert!(shows_text_node(&shown, ENGLISH_TITLE));
    assert!(shown.shows_text(ENGLISH_BODY));
    assert!(shown.shows_text(ENGLISH_SHARE));
    assert!(shown.shows_text(ENGLISH_SAFE_MODE));
    assert!(shown.sent.borrow().is_empty());

    shown.tap_part(&Part::DiagnosticsClose)?;
    assert!(!shown.shows(&Part::DiagnosticsDialog));
    assert!(!shows_text_node(&shown, ENGLISH_TITLE));

    shown.tap_part(&Part::DiagnosticsOpen)?;
    shown.settle_dialog()?;
    let dialog = shown.screen.bounds(&Part::DiagnosticsDialog.tag())?;
    let above = Point::new(dialog.center().x, dialog.y - Dp::new(8.0));
    shown.screen.tap_at(above);
    shown.screen.frame()?;
    assert!(!shown.shows(&Part::DiagnosticsDialog));
    assert!(!shows_text_node(&shown, ENGLISH_TITLE));
    assert!(shown.sent.borrow().is_empty());
    Ok(())
}

#[test]
fn tapping_share_logs_emits_the_action_and_closes_the_diagnostics_dialog() -> TestResult {
    let mut shown = Shown::new(idle())?;
    shown.tap_part(&Part::DiagnosticsOpen)?;

    shown.tap_part(&Part::Control(DeviceAction::ShareLogs))?;

    assert!(!shown.shows(&Part::DiagnosticsDialog));
    assert_eq!(*shown.sent.borrow(), [DeviceAction::ShareLogs]);
    Ok(())
}

#[test]
fn tapping_connect_in_safe_mode_emits_the_action_and_closes_the_diagnostics_dialog() -> TestResult {
    let mut shown = Shown::new(idle())?;
    shown.tap_part(&Part::DiagnosticsOpen)?;

    shown.tap_part(&Part::Control(DeviceAction::ConnectInSafeMode))?;

    assert!(!shown.shows(&Part::DiagnosticsDialog));
    assert_eq!(*shown.sent.borrow(), [DeviceAction::ConnectInSafeMode]);
    Ok(())
}

#[test]
fn diagnostics_hides_connect_in_safe_mode_while_connecting_and_shows_exit_when_override_active()
-> TestResult {
    let mut connecting = Shown::new(Connection::Connecting(Connecting::usb()))?;
    connecting.tap_part(&Part::DiagnosticsOpen)?;
    assert!(!connecting.shows(&Part::Control(DeviceAction::ConnectInSafeMode)));
    assert!(!connecting.shows(&Part::Control(DeviceAction::ExitSafeMode)));

    let mut next = connecting.state.get();
    next.safe_mode = SafeModeStatus::ActiveSession;
    connecting.state.set(next);
    connecting.screen.frame()?;
    assert!(connecting.shows_text(ENGLISH_SAFE_MODE_SESSION));
    assert!(!connecting.shows(&Part::Control(DeviceAction::ExitSafeMode)));
    assert!(!connecting.shows(&Part::Control(DeviceAction::ConnectInSafeMode)));

    let mut next = connecting.state.get();
    next.safe_mode = SafeModeStatus::Override;
    connecting.state.set(next);
    connecting.screen.frame()?;
    assert!(connecting.shows_text(ENGLISH_SAFE_MODE_ACTIVE));
    assert!(connecting.shows_text(ENGLISH_EXIT_SAFE_MODE));
    assert!(!connecting.shows(&Part::Control(DeviceAction::ConnectInSafeMode)));

    connecting.tap_part(&Part::Control(DeviceAction::ExitSafeMode))?;
    assert!(!connecting.shows(&Part::DiagnosticsDialog));
    assert_eq!(*connecting.sent.borrow(), [DeviceAction::ExitSafeMode]);

    let mut german = Shown::scaled(idle(), TextScaling::default(), Language::De)?;
    let mut german_state = german.state.get();
    german_state.safe_mode = SafeModeStatus::Override;
    german.state.set(german_state);
    german.screen.frame()?;
    german.tap_part(&Part::DiagnosticsOpen)?;
    assert!(german.shows_text(GERMAN_SAFE_MODE_ACTIVE));
    assert!(german.shows_text(GERMAN_EXIT_SAFE_MODE));

    let mut german_session = Shown::scaled(
        Connection::Connecting(Connecting::usb()),
        TextScaling::default(),
        Language::De,
    )?;
    let mut german_session_state = german_session.state.get();
    german_session_state.safe_mode = SafeModeStatus::ActiveSession;
    german_session.state.set(german_session_state);
    german_session.screen.frame()?;
    german_session.tap_part(&Part::DiagnosticsOpen)?;
    assert!(german_session.shows_text(GERMAN_SAFE_MODE_SESSION));
    assert!(!german_session.shows(&Part::Control(DeviceAction::ExitSafeMode)));
    Ok(())
}

#[test]
fn the_diagnostics_dialog_reads_in_german() -> TestResult {
    let mut shown = Shown::scaled(idle(), TextScaling::default(), Language::De)?;
    assert!(!shows_text_node(&shown, GERMAN_TITLE));

    shown.tap_part(&Part::DiagnosticsOpen)?;

    assert!(shows_text_node(&shown, GERMAN_TITLE));
    assert!(shown.shows_text(GERMAN_BODY));
    assert!(shown.shows_text(GERMAN_SHARE));
    assert!(shown.shows_text(GERMAN_SAFE_MODE));
    assert!(shown.shows_text("Schließen"));
    Ok(())
}

#[test]
fn the_diagnostics_dialog_is_named_by_its_title() -> TestResult {
    let mut shown = Shown::new(idle())?;
    shown.tap_part(&Part::DiagnosticsOpen)?;

    let dialogs: Vec<_> = (shown.screen.view().accessibility().nodes.values())
        .filter(|node| node.role == Role::Dialog)
        .map(|node| node.name.clone())
        .collect();

    assert_eq!(dialogs, [Some(ENGLISH_TITLE.to_owned())]);
    Ok(())
}

#[test]
fn the_diagnostics_dialog_and_its_controls_stay_on_a_narrow_device_at_double_text_size()
-> TestResult {
    let narrow = Size::new(Dp::new(320.0), Dp::new(640.0));
    let doubled = TextScaling::linear(2.0).ok_or(TestError::Scaling)?;
    for language in Language::ALL {
        let mut shown = Shown::scaled(idle(), doubled.clone(), language)?;
        shown
            .screen
            .set_viewport(Viewport::new(narrow, Density::ONE));
        shown.screen.frame()?;
        shown.tap_part(&Part::DiagnosticsOpen)?;
        shown.settle_dialog()?;

        let dialog = shown.screen.bounds(&Part::DiagnosticsDialog.tag())?;
        let share = shown
            .screen
            .bounds(&Part::Control(DeviceAction::ShareLogs).tag())?;
        let share_label = shown
            .screen
            .bounds(&Part::ButtonLabel(DeviceAction::ShareLogs).tag())?;
        let safe_mode = shown
            .screen
            .bounds(&Part::Control(DeviceAction::ConnectInSafeMode).tag())?;
        let safe_mode_label = shown
            .screen
            .bounds(&Part::ButtonLabel(DeviceAction::ConnectInSafeMode).tag())?;
        let close = shown.screen.bounds(&Part::DiagnosticsClose.tag())?;

        assert!(
            encloses(Rect::from_size(narrow), dialog),
            "{language:?} {dialog:?}"
        );
        assert!(encloses(dialog, share), "{language:?} {share:?} {dialog:?}");
        assert!(
            encloses(share, share_label),
            "{language:?} {share_label:?} {share:?}"
        );
        assert!(
            encloses(dialog, safe_mode),
            "{language:?} {safe_mode:?} {dialog:?}"
        );
        assert!(
            encloses(safe_mode, safe_mode_label),
            "{language:?} {safe_mode_label:?} {safe_mode:?}"
        );
        assert!(encloses(dialog, close), "{language:?} {close:?} {dialog:?}");
    }
    Ok(())
}

#[test]
fn the_diagnostics_button_is_mirrored_from_the_end_edge_and_present_while_connecting() -> TestResult
{
    let from_end = |direction| -> Result<Dp, TestError> {
        let shown = Shown::directed(idle(), direction)?;
        let panel = shown.screen.bounds(&Part::Panel.tag())?;
        let button = shown.screen.bounds(&Part::DiagnosticsOpen.tag())?;
        Ok(match direction {
            LayoutDirection::LeftToRight => (panel.x + panel.width) - (button.x + button.width),
            LayoutDirection::RightToLeft => button.x - panel.x,
        })
    };

    assert_eq!(
        from_end(LayoutDirection::RightToLeft)?,
        from_end(LayoutDirection::LeftToRight)?
    );

    let connecting = Shown::new(Connection::Connecting(Connecting::usb()))?;
    assert!(connecting.shows(&Part::DiagnosticsOpen));
    Ok(())
}

#[test]
fn diagnostics_dialog_with_live_status_details_stays_on_narrow_device_at_double_text_size()
-> TestResult {
    use std::time::Duration;

    use librehup_wireless_transport::{FailureReason, WirelessStage};
    use librehup_wireless_wait::{
        AttemptOutcome, ConnectedAudioProfiles, IdleReason, LastAttempt, Link, LiveStatus,
        RadioState, RememberedVehicleStatus, VehiclePresence, WifiStatus, WirelessPath,
    };

    let narrow = Size::new(Dp::new(320.0), Dp::new(640.0));
    let doubled = TextScaling::linear(2.0).ok_or(TestError::Scaling)?;
    let car = super::vehicle("Sample vehicle", "01")?;
    let status = LiveStatus {
        bluetooth: RadioState::On,
        wifi: WifiStatus::On,
        vehicle: VehiclePresence::Remembered(RememberedVehicleStatus {
            vehicle: car,
            link: Link::Working,
            link_age: Some(Duration::from_secs(75)),
            reconnected_after_drop: Some(Duration::from_secs(42)),
            audio_profiles: ConnectedAudioProfiles {
                hands_free: true,
                media: true,
            },
            listen_active: true,
        }),
        reason: IdleReason::VehicleRefusingStart {
            count: 3,
            since: Some(Duration::from_secs(45)),
        },
        last_attempt: Some(LastAttempt {
            path: WirelessPath::RememberedWifi,
            stage: Some(WirelessStage::Projection),
            outcome: AttemptOutcome::Failed(FailureReason::ConnectionFailed),
            ago: Some(Duration::from_secs(60)),
        }),
    };

    for language in Language::ALL {
        let mut shown = Shown::scaled(idle(), doubled.clone(), language)?;
        let mut next = shown.state.get();
        next.live_status = status.clone();
        shown.state.set(next);
        shown
            .screen
            .set_viewport(Viewport::new(narrow, Density::ONE));
        shown.screen.frame()?;
        shown.tap_part(&Part::DiagnosticsOpen)?;
        shown.settle_dialog()?;

        let dialog = shown.screen.bounds(&Part::DiagnosticsDialog.tag())?;
        let share = shown
            .screen
            .bounds(&Part::Control(DeviceAction::ShareLogs).tag())?;
        let close = shown.screen.bounds(&Part::DiagnosticsClose.tag())?;

        assert!(
            encloses(Rect::from_size(narrow), dialog),
            "{language:?} {dialog:?}"
        );
        assert!(encloses(dialog, share), "{language:?} {share:?} {dialog:?}");
        assert!(encloses(dialog, close), "{language:?} {close:?} {dialog:?}");
    }
    Ok(())
}
