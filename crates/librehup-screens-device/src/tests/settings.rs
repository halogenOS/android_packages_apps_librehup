// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::cell::RefCell;
use std::rc::Rc;

use lavashell_core::prelude::{Dp, Rect, Size};
use librehup_language::Language;
use librehup_screens_controls::Taps;
use librehup_screens_test_support::encloses;
use librehup_settings_core::{
    AppAccess, AppAccessKey, AppAccessPolicy, ConnectionSecuritySettings,
};

use super::{DEVICE, ShownSettings, TestResult};
use crate::part::Part;
use crate::settings::SettingsPage;
use crate::{AppAccessStatus, DeviceAction, SecuritySettingsStatus};

const NARROW_DEVICE: Size = Size::new(Dp::new(360.0), Dp::new(780.0));

#[test]
fn settings_root_switches_enforce_dependent_relock_state_and_emit_actions() -> TestResult {
    let mut shown = ShownSettings::new()?;
    assert!(shown.shows_drawn_text("Settings"));
    assert!(shown.shows_drawn_text("Phone only"));
    assert!(shown.shows_drawn_text("Connection"));
    assert!(shown.shows_drawn_text("Apps in car"));
    assert!(shown.shows_drawn_text("Require phone unlock"));
    assert!(shown.shows_drawn_text("Car screen opens right away, even while your phone is locked"));
    assert!(shown.shows_drawn_text("Lock phone when set down"));
    assert!(shown.shows_drawn_text("Available when phone unlock is required"));
    assert!(shown.shows_drawn_text("Lock all apps"));
    assert!(shown.shows_drawn_text("Require phone unlock before opening any app"));
    assert!(shown.shows_drawn_text("App access"));

    shown.tap_part(&Part::SettingsRelockWhenSetDown)?;
    assert!(shown.sent.borrow().is_empty());

    shown.tap_part(&Part::SettingsRequireUnlock)?;
    assert_eq!(*shown.sent.borrow(), [DeviceAction::SetRequireUnlock(true)]);
    shown.sent.borrow_mut().clear();

    shown.state.update(|state| {
        state.security_settings = ConnectionSecuritySettings::new(true, true);
    });
    shown.screen.frame()?;
    assert!(shown.shows_drawn_text("Car screen stays locked until you unlock your phone"));
    assert!(
        shown.shows_drawn_text("Re-lock phone after 5 s still on a charger or mount once unlocked")
    );

    shown.tap_part(&Part::SettingsRelockWhenSetDown)?;
    assert_eq!(
        *shown.sent.borrow(),
        [DeviceAction::SetRelockWhenSetDown(false)]
    );
    shown.sent.borrow_mut().clear();

    shown.tap_part(&Part::SettingsLockAllApps)?;
    assert_eq!(*shown.sent.borrow(), [DeviceAction::SetLockAllApps(true)]);
    shown.sent.borrow_mut().clear();

    shown.state.update(|state| {
        state.app_access = state.app_access.with_lock_all(true);
    });
    shown.screen.frame()?;
    shown.tap_part(&Part::SettingsLockAllApps)?;
    assert_eq!(*shown.sent.borrow(), [DeviceAction::SetLockAllApps(false)]);
    Ok(())
}

#[test]
fn settings_root_back_button_closes_host_while_app_access_subpage_handles_back_internally()
-> TestResult {
    let mut shown = ShownSettings::new()?;
    assert_eq!(shown.settings_screen.page(), SettingsPage::Root);
    assert!(!shown.settings_screen.handles_back());
    assert!(!shown.settings_screen.handle_back());
    assert!(!shown.closed.get());

    shown.tap_part(&Part::SettingsBack)?;
    assert!(shown.closed.get());

    shown.closed.set(false);
    shown.open_app_access()?;
    assert_eq!(shown.settings_screen.page(), SettingsPage::AppAccess);
    assert!(shown.settings_screen.handles_back());
    assert!(!shown.closed.get());

    assert!(shown.settings_screen.handle_back());
    shown.screen.frame()?;
    assert_eq!(shown.settings_screen.page(), SettingsPage::Root);
    assert!(!shown.settings_screen.handles_back());
    assert!(!shown.closed.get());
    Ok(())
}

#[test]
fn app_access_row_displays_live_localized_summary_for_all_policy_states() -> TestResult {
    let chat = AppAccessKey::package("org.example.chat");
    let maps = AppAccessKey::package("org.example.maps");
    let podcasts = AppAccessKey::package("org.example.podcasts");

    let cases = [
        (
            AppAccessPolicy::new(),
            "All apps shown",
            "Alle Apps angezeigt",
        ),
        (
            AppAccessPolicy::from_rules([
                (chat.clone(), AppAccess::Locked),
                (maps.clone(), AppAccess::Locked),
            ]),
            "2 locked",
            "2 gesperrt",
        ),
        (
            AppAccessPolicy::from_rules([(podcasts.clone(), AppAccess::Hidden)]),
            "1 hidden",
            "1 ausgeblendet",
        ),
        (
            AppAccessPolicy::from_rules([
                (chat.clone(), AppAccess::Locked),
                (maps, AppAccess::Locked),
                (podcasts.clone(), AppAccess::Hidden),
            ]),
            "2 locked · 1 hidden",
            "2 gesperrt · 1 ausgeblendet",
        ),
        (
            AppAccessPolicy::from_parts(true, [(chat, AppAccess::Locked)]),
            "All apps locked",
            "Alle Apps gesperrt",
        ),
        (
            AppAccessPolicy::from_parts(true, [(podcasts, AppAccess::Hidden)]),
            "All apps locked · 1 hidden",
            "Alle Apps gesperrt · 1 ausgeblendet",
        ),
    ];

    for (language, index) in [(Language::En, 0), (Language::De, 1)] {
        let mut shown = ShownSettings::in_language(language)?;
        for (policy, expected_en, expected_de) in &cases {
            let expected = if index == 0 {
                *expected_en
            } else {
                *expected_de
            };
            shown.state.update(|state| {
                state.app_access = policy.clone();
            });
            shown.screen.frame()?;
            assert!(
                shown.shows_drawn_text(expected),
                "expected summary {expected:?} in {language:?} for {policy:?}"
            );
        }
    }
    Ok(())
}

#[test]
fn security_and_app_access_error_notices_render_and_load_failure_disables_switches() -> TestResult {
    let mut shown = ShownSettings::new()?;
    shown.state.update(|state| {
        state.security_settings = ConnectionSecuritySettings::new(true, true);
        state.security_settings_status = SecuritySettingsStatus::SaveFailed;
    });
    shown.screen.frame()?;
    assert!(shown.shows(&Part::SettingsSecurityNotice));
    assert!(shown.shows_drawn_text("Could not save security settings changes."));

    shown.state.update(|state| {
        state.security_settings_status = SecuritySettingsStatus::LoadFailed;
        state.app_access_status = AppAccessStatus::LoadFailed;
    });
    shown.screen.frame()?;
    assert!(shown.shows_drawn_text(
        "Could not load saved security settings. Changes are disabled until the settings file can be read again."
    ));
    assert!(shown.shows_drawn_text(
        "Could not load saved app access rules. Changes are disabled until the rules file can be read again."
    ));

    shown.tap_part(&Part::SettingsRequireUnlock)?;
    shown.tap_part(&Part::SettingsRelockWhenSetDown)?;
    shown.tap_part(&Part::SettingsLockAllApps)?;
    assert!(shown.sent.borrow().is_empty());
    Ok(())
}

#[test]
fn settings_page_transitions_notify_back_observer_immediately_before_next_frame() -> TestResult {
    let observed = Rc::new(RefCell::new(Vec::new()));
    let record = Rc::clone(&observed);
    let mut shown = ShownSettings::with_back_observer(
        Language::En,
        DEVICE,
        Taps::new(move |enabled| record.borrow_mut().push(enabled)),
    )?;

    shown.screen.tap(&Part::SettingsAppAccess.tag())?;
    assert_eq!(*observed.borrow(), [true]);
    shown.screen.frame()?;

    shown.screen.tap(&Part::SettingsBack.tag())?;
    assert_eq!(*observed.borrow(), [true, false]);
    shown.screen.frame()?;

    shown.open_app_access()?;
    assert!(shown.settings_screen.handle_back());
    assert_eq!(*observed.borrow(), [true, false, true, false]);
    Ok(())
}

#[test]
fn settings_root_fits_without_overflow_on_360dp_and_412dp_in_en_and_de() -> TestResult {
    for size in [NARROW_DEVICE, DEVICE] {
        let viewport = Rect::from_size(size);
        for language in [Language::En, Language::De] {
            let mut shown = ShownSettings::sized(language, size)?;
            shown.state.update(|state| {
                state.security_settings = ConnectionSecuritySettings::new(true, true);
            });
            shown.screen.frame()?;

            let expected_badge = match language {
                Language::En => "Phone only",
                Language::De => "Nur auf diesem Telefon",
            };
            assert!(shown.shows_drawn_text(expected_badge));

            let back = shown.screen.bounds(&Part::SettingsBack.tag())?;
            let min_touch = shown.theme.spacing.touch;
            assert!(
                back.width >= min_touch && back.height >= min_touch,
                "back button {back:?} should be at least {min_touch:?}"
            );

            for part in [
                Part::SettingsBack,
                Part::SettingsPhoneOnlyBadge,
                Part::SettingsRequireUnlock,
                Part::SettingsRelockWhenSetDown,
                Part::SettingsLockAllApps,
                Part::SettingsAppAccess,
            ] {
                let bounds = shown.screen.bounds(&part.tag())?;
                assert!(
                    encloses(viewport, bounds),
                    "{part:?} ({bounds:?}) overflowed viewport {viewport:?} ({language:?})"
                );
            }
        }
    }
    Ok(())
}
