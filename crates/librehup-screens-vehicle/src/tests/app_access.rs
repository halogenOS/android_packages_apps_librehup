// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use lavashell_core::prelude::{Dp, Point, Role};
use librehup_language::Language;
use librehup_projection_api::{ShellKey, UnlockKey, UnlockPromptState};
use librehup_screens_launcher::{
    LaunchableActivity, LauncherAction, Part as LauncherPart, ProjectedApp,
};
use librehup_screens_taskbar::Part as TaskbarPart;
use librehup_screens_test_support::encloses;
use librehup_settings_core::{AppAccess, AppAccessKey, AppAccessPolicy, DisplaySettings};
use librehup_shell_model::{
    ActivityName, CardId, CardName, HomeApp, HomeApps, HomeAppsChange, HostedApp, PageNumber,
    ProviderId, Shell, ShellWindow, WindowRequest,
};
use librehup_templated_apps::TemplatedAppId;

use super::{
    Listed, SCREENS, SETTINGS, TestResult, Vehicle, WIDE, hosted_change, nothing_on_home, theme,
};
use crate::VehiclePart;
use crate::unlock_gate::{AppUnlockGate, UnlockDotState, UnlockOutcome, UnlockStage};
use crate::unlock_overlay::UNLOCK_CONFIRMATION_HOLD;

#[test]
fn unlock_gate_prev_then_next_unlocks_and_lights_both_dots() {
    let mut gate = AppUnlockGate::new();
    assert_eq!(gate.stage(), UnlockStage::WaitingForPrevious);
    assert_eq!(
        gate.dots(),
        (UnlockDotState::Inactive, UnlockDotState::Inactive)
    );

    assert_eq!(gate.press(UnlockKey::Previous), UnlockOutcome::Pending);
    assert_eq!(gate.stage(), UnlockStage::WaitingForNext);
    assert_eq!(
        gate.dots(),
        (UnlockDotState::Active, UnlockDotState::Inactive)
    );

    assert_eq!(gate.press(UnlockKey::Next), UnlockOutcome::Unlocked);
    assert_eq!(gate.stage(), UnlockStage::Unlocked);
    assert_eq!(
        gate.dots(),
        (UnlockDotState::Active, UnlockDotState::Active)
    );
}

#[test]
fn unlock_gate_next_twice_without_previous_keeps_dots_neutral_then_dismisses() {
    let mut gate = AppUnlockGate::new();

    assert_eq!(gate.press(UnlockKey::Next), UnlockOutcome::Pending);
    assert_eq!(gate.stage(), UnlockStage::OneNextPressed);
    assert_eq!(
        gate.dots(),
        (UnlockDotState::Inactive, UnlockDotState::Inactive)
    );

    assert_eq!(gate.press(UnlockKey::Next), UnlockOutcome::Dismissed);
    assert_eq!(gate.stage(), UnlockStage::Dismissed);
    assert_eq!(
        gate.dots(),
        (UnlockDotState::Inactive, UnlockDotState::Inactive)
    );
}

#[test]
fn unlock_gate_next_then_prev_then_next_resets_reject_count_and_unlocks() {
    let mut gate = AppUnlockGate::new();

    assert_eq!(gate.press(UnlockKey::Next), UnlockOutcome::Pending);
    assert_eq!(gate.press(UnlockKey::Previous), UnlockOutcome::Pending);
    assert_eq!(
        gate.dots(),
        (UnlockDotState::Active, UnlockDotState::Inactive)
    );
    assert_eq!(gate.press(UnlockKey::Next), UnlockOutcome::Unlocked);
    assert_eq!(
        gate.dots(),
        (UnlockDotState::Active, UnlockDotState::Active)
    );
}

#[test]
fn unlock_gate_repeated_previous_stays_at_dot_one_then_unlocks_on_next() {
    let mut gate = AppUnlockGate::new();

    assert_eq!(gate.press(UnlockKey::Previous), UnlockOutcome::Pending);
    assert_eq!(gate.press(UnlockKey::Previous), UnlockOutcome::Pending);
    assert_eq!(gate.stage(), UnlockStage::WaitingForNext);
    assert_eq!(
        gate.dots(),
        (UnlockDotState::Active, UnlockDotState::Inactive)
    );
    assert_eq!(gate.press(UnlockKey::Next), UnlockOutcome::Unlocked);
}

fn chat_activity() -> ActivityName {
    ActivityName::new("org.example.chat", ".Main")
}

fn maps_activity() -> ActivityName {
    ActivityName::new("org.example.maps", ".Main")
}

fn vehicle_with_activities(language: Language) -> Result<Vehicle, super::TestError> {
    vehicle_on(WIDE, language)
}

fn vehicle_on(video: super::Video, language: Language) -> Result<Vehicle, super::TestError> {
    let listed = Listed {
        apps: Vec::new(),
        activities: vec![
            LaunchableActivity {
                name: chat_activity(),
                label: "Chat".to_owned(),
                icon: None,
            },
            LaunchableActivity {
                name: maps_activity(),
                label: "Maps".to_owned(),
                icon: None,
            },
        ],
        cards_on_home: nothing_on_home(),
        home_apps: HomeApps::new(),
    };
    Vehicle::listing_in_language(
        video,
        DisplaySettings::default(),
        listed,
        lavashell_test_fixtures::facts(),
        language,
    )
}

fn texts_of(vehicle: &Vehicle) -> Vec<String> {
    (vehicle.shown.view().accessibility().nodes.values())
        .filter(|node| node.role == Role::Text)
        .filter_map(|node| node.name.clone())
        .collect()
}

fn node_name_of(vehicle: &Vehicle, part: VehiclePart) -> Result<Option<String>, super::TestError> {
    let bounds = vehicle.bounds(&part.tag())?;
    let nodes = vehicle.shown.view().accessibility().nodes.values();
    Ok((nodes.filter(|node| node.bounds == bounds)).find_map(|node| node.name.clone()))
}

fn activity_tag(vehicle: &Vehicle, target: &ActivityName) -> String {
    let place = vehicle
        .screen
        .screens
        .activities
        .iter()
        .find(|(_, listed)| listed.name == *target)
        .map_or_else(
            || panic!("activity {target} not listed"),
            |(place, _)| place,
        );
    LauncherPart::Activity(place).tag()
}

fn activity_is_open(vehicle: &mut Vehicle, target: &ActivityName) -> bool {
    let frames = vehicle
        .window_frames
        .frames_in(vehicle.shown.view())
        .unwrap_or_else(|error| panic!("{error}"));
    frames.iter().any(|frame| {
        matches!(
            &frame.window,
            ShellWindow::Page {
                app: HostedApp::Activity(activity),
                ..
            } if activity == target
        )
    })
}

fn dot_is_filled_with(
    vehicle: &Vehicle,
    part: VehiclePart,
    expected: lavashell_core::prelude::Color,
) -> Result<bool, super::TestError> {
    let bounds = vehicle.bounds(&part.tag())?;
    let fills = vehicle.shown.fills_at(bounds.center());
    Ok(fills.iter().any(|fill| fill.color == expected))
}

#[test]
fn prev_then_next_visibly_lights_both_dots_before_opening_the_app() -> TestResult {
    let mut vehicle = vehicle_with_activities(Language::En)?;
    let colors = theme().colors;
    vehicle.screen.set_app_access(
        AppAccessPolicy::new().with(AppAccessKey::package("org.example.chat"), AppAccess::Locked),
    );
    vehicle.settle()?;

    vehicle.open_launcher()?;
    let chat_tag = activity_tag(&vehicle, &chat_activity());
    vehicle.tap(&chat_tag)?;

    assert!(vehicle.composes(&VehiclePart::UnlockScrim.tag()));
    assert!(vehicle.composes(&VehiclePart::UnlockCard.tag()));
    assert!(vehicle.composes(&VehiclePart::UnlockDotFirst.tag()));
    assert!(vehicle.composes(&VehiclePart::UnlockDotSecond.tag()));
    assert!(vehicle.composes(&VehiclePart::UnlockCancel.tag()));
    assert!(!activity_is_open(&mut vehicle, &chat_activity()));
    assert_eq!(
        *vehicle.unlock_prompts.borrow(),
        [UnlockPromptState::Active]
    );
    let shown_texts = texts_of(&vehicle);
    assert!(shown_texts.iter().any(|text| text == "Chat"));
    assert!(shown_texts.iter().any(|text| text == "App locked"));
    assert!(
        shown_texts
            .iter()
            .any(|text| text == "Unlock from the steering wheel")
    );
    assert!(
        shown_texts
            .iter()
            .all(|text| !text.contains("Previous") && !text.contains("Next"))
    );
    assert_eq!(
        node_name_of(&vehicle, VehiclePart::UnlockCancel)?,
        Some("Cancel".to_owned())
    );
    assert!(dot_is_filled_with(
        &vehicle,
        VehiclePart::UnlockDotFirst,
        colors.neutral_container
    )?);
    assert!(dot_is_filled_with(
        &vehicle,
        VehiclePart::UnlockDotSecond,
        colors.neutral_container
    )?);

    assert!(vehicle.screen.press_unlock_key(UnlockKey::Previous));
    vehicle.shown.frame()?;
    assert!(vehicle.composes(&VehiclePart::UnlockCard.tag()));
    assert!(dot_is_filled_with(
        &vehicle,
        VehiclePart::UnlockDotFirst,
        colors.primary
    )?);
    assert!(dot_is_filled_with(
        &vehicle,
        VehiclePart::UnlockDotSecond,
        colors.neutral_container
    )?);
    assert!(!activity_is_open(&mut vehicle, &chat_activity()));

    assert!(vehicle.screen.press_unlock_key(UnlockKey::Next));
    vehicle.shown.frame()?;
    assert!(vehicle.composes(&VehiclePart::UnlockCard.tag()));
    assert!(dot_is_filled_with(
        &vehicle,
        VehiclePart::UnlockDotFirst,
        colors.primary
    )?);
    assert!(dot_is_filled_with(
        &vehicle,
        VehiclePart::UnlockDotSecond,
        colors.primary
    )?);
    assert!(!activity_is_open(&mut vehicle, &chat_activity()));

    let half_hold = UNLOCK_CONFIRMATION_HOLD / 2;
    vehicle.screen.advance(half_hold);
    vehicle.shown.frame()?;
    assert!(vehicle.composes(&VehiclePart::UnlockCard.tag()));
    assert!(!activity_is_open(&mut vehicle, &chat_activity()));

    vehicle
        .screen
        .advance(half_hold + Duration::from_millis(10));
    vehicle.settle()?;
    assert!(!vehicle.composes(&VehiclePart::UnlockCard.tag()));
    assert!(activity_is_open(&mut vehicle, &chat_activity()));
    assert_eq!(
        *vehicle.unlock_prompts.borrow(),
        [UnlockPromptState::Active, UnlockPromptState::Inactive]
    );
    Ok(())
}

#[test]
fn unlock_overlay_reports_next_advance_during_confirmation_hold() -> TestResult {
    let mut vehicle = vehicle_with_activities(Language::En)?;
    vehicle.screen.set_app_access(
        AppAccessPolicy::new().with(AppAccessKey::package("org.example.chat"), AppAccess::Locked),
    );
    vehicle.settle()?;
    assert_eq!(vehicle.screen.next_advance(), None);

    vehicle.open_launcher()?;
    let chat_tag = activity_tag(&vehicle, &chat_activity());
    vehicle.tap(&chat_tag)?;
    assert_eq!(vehicle.screen.next_advance(), None);

    assert!(vehicle.screen.press_unlock_key(UnlockKey::Previous));
    assert_eq!(vehicle.screen.next_advance(), None);

    assert!(vehicle.screen.press_unlock_key(UnlockKey::Next));
    assert_eq!(
        vehicle.screen.next_advance(),
        Some(UNLOCK_CONFIRMATION_HOLD)
    );

    let half_hold = UNLOCK_CONFIRMATION_HOLD / 2;
    vehicle.screen.advance(half_hold);
    assert_eq!(
        vehicle.screen.next_advance(),
        Some(UNLOCK_CONFIRMATION_HOLD.saturating_sub(half_hold))
    );

    vehicle.screen.advance(UNLOCK_CONFIRMATION_HOLD);
    assert_eq!(vehicle.screen.next_advance(), None);
    Ok(())
}

#[test]
fn stray_unlock_keys_when_overlay_is_closed_return_false_for_media_fallback() -> TestResult {
    let vehicle = vehicle_with_activities(Language::En)?;

    assert!(!vehicle.screen.press_unlock_key(UnlockKey::Previous));
    assert!(!vehicle.screen.press_unlock_key(UnlockKey::Next));
    Ok(())
}

#[test]
fn unlock_overlay_localizes_in_german_and_next_twice_dismisses_without_opening() -> TestResult {
    let mut vehicle = vehicle_with_activities(Language::De)?;
    vehicle.screen.set_app_access(
        AppAccessPolicy::new().with(AppAccessKey::package("org.example.chat"), AppAccess::Locked),
    );
    vehicle.settle()?;

    vehicle.open_launcher()?;
    let chat_tag = activity_tag(&vehicle, &chat_activity());
    vehicle.tap(&chat_tag)?;

    let shown_texts = texts_of(&vehicle);
    assert!(shown_texts.iter().any(|text| text == "App gesperrt"));
    assert!(
        shown_texts
            .iter()
            .any(|text| text == "Am Lenkrad entsperren")
    );
    assert!(
        shown_texts
            .iter()
            .all(|text| !text.contains("Zurück") && !text.contains("Weiter"))
    );
    assert_eq!(
        node_name_of(&vehicle, VehiclePart::UnlockCancel)?,
        Some("Abbrechen".to_owned())
    );

    assert!(vehicle.screen.press_unlock_key(UnlockKey::Next));
    vehicle.settle()?;
    assert!(vehicle.composes(&VehiclePart::UnlockCard.tag()));

    assert!(vehicle.screen.press_unlock_key(UnlockKey::Next));
    vehicle.settle()?;
    assert!(!vehicle.composes(&VehiclePart::UnlockCard.tag()));
    assert!(!activity_is_open(&mut vehicle, &chat_activity()));
    assert_eq!(
        *vehicle.unlock_prompts.borrow(),
        [UnlockPromptState::Active, UnlockPromptState::Inactive]
    );
    Ok(())
}

#[test]
fn cancel_scrim_and_back_dismiss_unlock_overlay_cleanly_without_opening_the_app() -> TestResult {
    let mut vehicle = vehicle_with_activities(Language::En)?;
    vehicle.screen.set_app_access(
        AppAccessPolicy::new().with(AppAccessKey::package("org.example.chat"), AppAccess::Locked),
    );
    vehicle.settle()?;
    let chat_tag = activity_tag(&vehicle, &chat_activity());

    vehicle.open_launcher()?;
    vehicle.tap(&chat_tag)?;
    assert!(vehicle.composes(&VehiclePart::UnlockCard.tag()));
    vehicle.tap(&VehiclePart::UnlockCancel.tag())?;
    assert!(!vehicle.composes(&VehiclePart::UnlockCard.tag()));
    assert!(!activity_is_open(&mut vehicle, &chat_activity()));

    vehicle.tap(&chat_tag)?;
    let card = vehicle.bounds(&VehiclePart::UnlockCard.tag())?;
    let scrim_spot = Point::new(card.x - Dp::new(20.0), card.center().y);
    vehicle.shown.tap_at(scrim_spot);
    vehicle.settle()?;
    assert!(!vehicle.composes(&VehiclePart::UnlockCard.tag()));
    assert!(!activity_is_open(&mut vehicle, &chat_activity()));

    vehicle.tap(&chat_tag)?;
    assert!(vehicle.composes(&VehiclePart::UnlockCard.tag()));
    vehicle.screen.press_key(ShellKey::Back);
    vehicle.settle()?;
    assert!(!vehicle.composes(&VehiclePart::UnlockCard.tag()));
    assert!(vehicle.composes(&LauncherPart::Card.tag()));
    assert!(!activity_is_open(&mut vehicle, &chat_activity()));

    assert_eq!(
        *vehicle.unlock_prompts.borrow(),
        [
            UnlockPromptState::Active,
            UnlockPromptState::Inactive,
            UnlockPromptState::Active,
            UnlockPromptState::Inactive,
            UnlockPromptState::Active,
            UnlockPromptState::Inactive,
        ]
    );
    Ok(())
}

#[test]
fn locked_and_hidden_apps_cannot_stay_on_home_or_join_home() -> TestResult {
    let provider = ProviderId::new("org.example.nav/.Home");
    let listed = Listed {
        apps: Vec::new(),
        activities: vec![LaunchableActivity {
            name: chat_activity(),
            label: "Chat".to_owned(),
            icon: None,
        }],
        cards_on_home: nothing_on_home(),
        home_apps: HomeApps::new(),
    };
    let mut vehicle = Vehicle::listing(WIDE, DisplaySettings::default(), listed)?;
    vehicle.screen.set_projected_apps(vec![ProjectedApp {
        provider: provider.clone(),
        label: "Nav".to_owned(),
        icon: None,
        opens_full_screen: true,
        offers_home: true,
    }]);
    vehicle.screen.set_offered_homes(vec![provider.clone()]);
    vehicle
        .home_apps
        .change(hosted_change(HomeAppsChange::Add(HostedApp::Projected(
            provider.clone(),
        ))));
    vehicle.settle()?;
    assert!(vehicle.composes(&TaskbarPart::HomeSlot { place: 0 }.tag()));

    vehicle.screen.set_app_access(
        AppAccessPolicy::new().with(AppAccessKey::provider(provider.clone()), AppAccess::Locked),
    );
    vehicle.settle()?;
    assert!(!vehicle.composes(&TaskbarPart::HomeSlot { place: 0 }.tag()));

    vehicle.screen.set_app_access(AppAccessPolicy::from_rules([
        (AppAccessKey::package("org.example.chat"), AppAccess::Locked),
        (AppAccessKey::provider(provider), AppAccess::Hidden),
    ]));
    vehicle.settle()?;
    let chat_hosted = HostedApp::Activity(chat_activity());
    vehicle
        .screen
        .taps
        .launcher
        .send(LauncherAction::ChangeHome(hosted_change(
            HomeAppsChange::Add(chat_hosted.clone()),
        )));
    vehicle.settle()?;
    assert!(!vehicle.home_apps.with(|apps| {
        apps.listed()
            .contains(&HomeApp::Hosted(chat_hosted.clone()))
    }));

    vehicle.open_launcher()?;
    let settings_tag = vehicle.app_tag(SETTINGS)?;
    assert!(vehicle.composes(&settings_tag));
    vehicle.tap(&settings_tag)?;
    assert!(!vehicle.composes(&VehiclePart::UnlockCard.tag()));
    Ok(())
}

#[test]
fn locking_or_hiding_an_open_app_closes_it_immediately() -> TestResult {
    let mut vehicle = vehicle_with_activities(Language::En)?;
    vehicle.open_launcher()?;
    let chat_tag = activity_tag(&vehicle, &chat_activity());
    vehicle.tap(&chat_tag)?;
    assert!(activity_is_open(&mut vehicle, &chat_activity()));

    vehicle.screen.set_app_access(
        AppAccessPolicy::new().with(AppAccessKey::package("org.example.chat"), AppAccess::Locked),
    );
    vehicle.settle()?;
    assert!(!activity_is_open(&mut vehicle, &chat_activity()));

    vehicle.open_launcher()?;
    let maps_tag = activity_tag(&vehicle, &maps_activity());
    vehicle.tap(&maps_tag)?;
    assert!(activity_is_open(&mut vehicle, &maps_activity()));

    vehicle.screen.set_app_access(
        AppAccessPolicy::new().with(AppAccessKey::package("org.example.maps"), AppAccess::Hidden),
    );
    vehicle.settle()?;
    assert!(!activity_is_open(&mut vehicle, &maps_activity()));
    Ok(())
}

#[test]
fn window_requests_templated_opens_and_now_playing_projected_opens_are_gated() -> TestResult {
    let provider = ProviderId::new("org.example.music/.Projected");
    let templated = TemplatedAppId::new("org.example.nav", ".Car");
    let mut vehicle = vehicle_with_activities(Language::En)?;
    vehicle.screen.set_projected_apps(vec![ProjectedApp {
        provider: provider.clone(),
        label: "Music".to_owned(),
        icon: None,
        opens_full_screen: true,
        offers_home: false,
    }]);
    vehicle.screen.set_app_access(AppAccessPolicy::from_rules([
        (AppAccessKey::provider(provider.clone()), AppAccess::Hidden),
        (AppAccessKey::package("org.example.nav"), AppAccess::Hidden),
    ]));
    vehicle.settle()?;

    let refused = vehicle
        .screen
        .apply_window_requests(vec![WindowRequest::OpenApp {
            app: provider.clone(),
            first_page: PageNumber::new(1),
        }]);
    assert_eq!(refused, []);
    vehicle.screen.open_templated_app(templated.clone());
    vehicle.screen.open_projected_app(provider.clone());
    vehicle.settle()?;
    assert!(!vehicle.composes(&VehiclePart::UnlockCard.tag()));
    assert_eq!(vehicle.hosted_frames()?, []);
    assert!(vehicle.projected_opened.borrow().is_empty());

    vehicle.screen.set_app_access(AppAccessPolicy::from_rules([
        (AppAccessKey::provider(provider.clone()), AppAccess::Locked),
        (AppAccessKey::package("org.example.nav"), AppAccess::Locked),
    ]));
    vehicle.settle()?;

    let refused = vehicle
        .screen
        .apply_window_requests(vec![WindowRequest::OpenApp {
            app: provider.clone(),
            first_page: PageNumber::new(2),
        }]);
    assert_eq!(refused, []);
    vehicle.settle()?;
    assert!(vehicle.composes(&VehiclePart::UnlockCard.tag()));
    assert_eq!(vehicle.hosted_frames()?, []);

    assert!(vehicle.screen.press_unlock_key(UnlockKey::Previous));
    assert!(vehicle.screen.press_unlock_key(UnlockKey::Next));
    vehicle.screen.advance(UNLOCK_CONFIRMATION_HOLD);
    vehicle.settle()?;
    assert!(!vehicle.composes(&VehiclePart::UnlockCard.tag()));
    assert!(vehicle.hosted_frames()?.iter().any(|frame| {
        matches!(
            &frame.window,
            ShellWindow::Page {
                app: HostedApp::Projected(opened),
                ..
            } if *opened == provider
        )
    }));

    vehicle.screen.open_templated_app(templated);
    vehicle.settle()?;
    assert!(vehicle.composes(&VehiclePart::UnlockCard.tag()));
    vehicle.screen.press_key(ShellKey::Back);
    vehicle.settle()?;

    vehicle.screen.set_app_access(AppAccessPolicy::new());
    vehicle.settle()?;
    vehicle.screen.set_app_access(
        AppAccessPolicy::new().with(AppAccessKey::provider(provider.clone()), AppAccess::Locked),
    );
    vehicle.settle()?;
    vehicle.screen.open_projected_app(provider.clone());
    vehicle.settle()?;
    assert!(vehicle.composes(&VehiclePart::UnlockCard.tag()));
    assert!(vehicle.projected_opened.borrow().is_empty());

    assert!(vehicle.screen.press_unlock_key(UnlockKey::Previous));
    assert!(vehicle.screen.press_unlock_key(UnlockKey::Next));
    vehicle.screen.advance(UNLOCK_CONFIRMATION_HOLD);
    vehicle.settle()?;
    assert_eq!(vehicle.projected_opened.take(), [provider]);
    Ok(())
}

#[test]
fn hosted_windows_behind_unlock_overlay_are_not_shown() -> TestResult {
    let mut vehicle = vehicle_with_activities(Language::En)?;
    vehicle.open_launcher()?;
    let maps_tag = activity_tag(&vehicle, &maps_activity());
    vehicle.tap(&maps_tag)?;
    assert!(vehicle.hosted_frames()?.iter().any(|frame| frame.shown
        && matches!(
            &frame.window,
            ShellWindow::Page {
                app: HostedApp::Activity(activity),
                ..
            } if *activity == maps_activity()
        )));

    let locked_provider = ProviderId::new("org.example.secret/.Projected");
    vehicle.screen.set_app_access(AppAccessPolicy::new().with(
        AppAccessKey::provider(locked_provider.clone()),
        AppAccess::Locked,
    ));
    vehicle.screen.open_projected_app(locked_provider);
    vehicle.settle()?;
    assert!(vehicle.composes(&VehiclePart::UnlockCard.tag()));
    assert!(
        vehicle.hosted_frames()?.iter().all(|frame| !frame.shown),
        "no hosted window behind the unlock overlay may report shown=true"
    );
    Ok(())
}

#[test]
fn locked_and_hidden_apps_cards_are_filtered_from_home() -> TestResult {
    let provider = ProviderId::new("org.example.private/.Projected");
    let private_card = CardId::new(provider.clone(), CardName::new("status"));
    let mut vehicle = vehicle_with_activities(Language::En)?;
    let mut shell = Shell::new();
    shell.register_card(private_card.clone(), 0, true)?;
    vehicle.screen.set_shell(shell);
    vehicle.settle()?;
    assert!(vehicle.composes(&private_card.to_string()));

    vehicle.screen.set_app_access(
        AppAccessPolicy::new().with(AppAccessKey::provider(provider.clone()), AppAccess::Locked),
    );
    vehicle.settle()?;
    assert!(!vehicle.composes(&private_card.to_string()));

    vehicle.screen.set_app_access(
        AppAccessPolicy::new().with(AppAccessKey::provider(provider), AppAccess::Hidden),
    );
    vehicle.settle()?;
    assert!(!vehicle.composes(&private_card.to_string()));
    Ok(())
}

#[test]
fn unlock_overlay_fits_wide_square_and_portrait_screens_in_english_and_german() -> TestResult {
    for video in SCREENS {
        for language in [Language::En, Language::De] {
            let mut vehicle = vehicle_on(video, language)?;
            vehicle.screen.set_app_access(
                AppAccessPolicy::new()
                    .with(AppAccessKey::package("org.example.chat"), AppAccess::Locked),
            );
            vehicle.settle()?;
            vehicle.open_launcher()?;
            let chat_tag = activity_tag(&vehicle, &chat_activity());
            vehicle.tap(&chat_tag)?;

            let content = video.content()?;
            let card = vehicle.bounds(&VehiclePart::UnlockCard.tag())?;
            let first_dot = vehicle.bounds(&VehiclePart::UnlockDotFirst.tag())?;
            let second_dot = vehicle.bounds(&VehiclePart::UnlockDotSecond.tag())?;
            let cancel = vehicle.bounds(&VehiclePart::UnlockCancel.tag())?;

            assert!(
                encloses(content, card),
                "card {card:?} overflows content {content:?} on {video:?} ({language:?})"
            );
            assert!(
                encloses(card, first_dot),
                "dot 0 {first_dot:?} overflows card {card:?} on {video:?} ({language:?})"
            );
            assert!(
                encloses(card, second_dot),
                "dot 1 {second_dot:?} overflows card {card:?} on {video:?} ({language:?})"
            );
            assert!(
                encloses(card, cancel),
                "cancel {cancel:?} overflows card {card:?} on {video:?} ({language:?})"
            );
        }
    }
    Ok(())
}

#[test]
fn closing_the_launcher_or_unlocking_policy_dismisses_the_unlock_overlay() -> TestResult {
    let mut vehicle = vehicle_with_activities(Language::En)?;
    vehicle.screen.set_app_access(
        AppAccessPolicy::new().with(AppAccessKey::package("org.example.chat"), AppAccess::Locked),
    );
    vehicle.settle()?;
    let chat_tag = activity_tag(&vehicle, &chat_activity());

    vehicle.open_launcher()?;
    vehicle.tap(&chat_tag)?;
    assert!(vehicle.composes(&VehiclePart::UnlockCard.tag()));

    vehicle.screen.set_app_access(AppAccessPolicy::new());
    vehicle.settle()?;
    assert!(!vehicle.composes(&VehiclePart::UnlockCard.tag()));
    assert!(!activity_is_open(&mut vehicle, &chat_activity()));

    vehicle.screen.set_app_access(
        AppAccessPolicy::new().with(AppAccessKey::package("org.example.chat"), AppAccess::Locked),
    );
    vehicle.settle()?;
    vehicle.tap(&chat_tag)?;
    assert!(vehicle.composes(&VehiclePart::UnlockCard.tag()));
    vehicle
        .screen
        .open_templated_app(TemplatedAppId::new("org.example.nav", ".Car"));
    vehicle.settle()?;
    assert!(!vehicle.composes(&VehiclePart::UnlockCard.tag()));
    assert!(!activity_is_open(&mut vehicle, &chat_activity()));
    Ok(())
}

fn frame_shown(vehicle: &mut Vehicle, target: &HostedApp) -> Result<bool, super::TestError> {
    Ok(vehicle.hosted_frames()?.iter().any(|frame| {
        frame.shown
            && matches!(
                &frame.window,
                ShellWindow::Page { app, .. } if app == target
            )
    }))
}

fn complete_unlock(vehicle: &mut Vehicle) -> Result<(), super::TestError> {
    assert!(vehicle.composes(&VehiclePart::UnlockCard.tag()));
    assert!(vehicle.screen.press_unlock_key(UnlockKey::Previous));
    assert!(vehicle.screen.press_unlock_key(UnlockKey::Next));
    vehicle.screen.advance(UNLOCK_CONFIRMATION_HOLD);
    vehicle.settle()
}

fn dismiss_unlock_by_keys(vehicle: &mut Vehicle) -> Result<(), super::TestError> {
    assert!(vehicle.composes(&VehiclePart::UnlockCard.tag()));
    assert!(vehicle.screen.press_unlock_key(UnlockKey::Next));
    assert!(vehicle.screen.press_unlock_key(UnlockKey::Next));
    vehicle.settle()
}

#[test]
fn unlocked_projected_launch_never_leaves_stale_authorization_after_locking() -> TestResult {
    let provider = ProviderId::new("org.example.music/.Projected");
    let mut vehicle = vehicle_with_activities(Language::En)?;
    vehicle.screen.set_projected_apps(vec![ProjectedApp {
        provider: provider.clone(),
        label: "Music".to_owned(),
        icon: None,
        opens_full_screen: true,
        offers_home: false,
    }]);
    vehicle.settle()?;

    vehicle.screen.open_projected_app(provider.clone());
    vehicle.settle()?;
    assert_eq!(
        vehicle.projected_opened.take().as_slice(),
        std::slice::from_ref(&provider)
    );

    vehicle.screen.set_app_access(
        AppAccessPolicy::new().with(AppAccessKey::provider(provider.clone()), AppAccess::Locked),
    );
    vehicle.settle()?;

    let refused = vehicle
        .screen
        .apply_window_requests(vec![WindowRequest::OpenApp {
            app: provider.clone(),
            first_page: PageNumber::new(1),
        }]);
    assert_eq!(refused, []);
    vehicle.settle()?;
    assert!(vehicle.composes(&VehiclePart::UnlockCard.tag()));
    assert!(!frame_shown(
        &mut vehicle,
        &HostedApp::Projected(provider.clone())
    )?);

    dismiss_unlock_by_keys(&mut vehicle)?;
    assert!(!vehicle.composes(&VehiclePart::UnlockCard.tag()));

    vehicle.open_launcher()?;
    let projected_tag = LauncherPart::Projected(
        vehicle
            .screen
            .inputs
            .projected_apps
            .peek_with(|apps| apps.iter().next().map(|(place, _)| place))
            .unwrap_or_else(|| panic!("projected app not listed")),
    )
    .tag();
    vehicle.tap(&projected_tag)?;
    complete_unlock(&mut vehicle)?;
    assert_eq!(
        vehicle.projected_opened.take().as_slice(),
        std::slice::from_ref(&provider)
    );

    let refused = vehicle
        .screen
        .apply_window_requests(vec![WindowRequest::OpenApp {
            app: provider.clone(),
            first_page: PageNumber::new(2),
        }]);
    assert_eq!(refused, []);
    vehicle.settle()?;
    assert!(!vehicle.composes(&VehiclePart::UnlockCard.tag()));
    assert!(frame_shown(
        &mut vehicle,
        &HostedApp::Projected(provider.clone())
    )?);

    let refused = vehicle
        .screen
        .apply_window_requests(vec![WindowRequest::Close(ShellWindow::Page {
            app: provider.clone(),
            page: PageNumber::new(2),
        })]);
    assert_eq!(refused, []);
    let refused = vehicle
        .screen
        .apply_window_requests(vec![WindowRequest::OpenApp {
            app: provider.clone(),
            first_page: PageNumber::new(3),
        }]);
    assert_eq!(refused, []);
    vehicle.settle()?;
    assert!(vehicle.composes(&VehiclePart::UnlockCard.tag()));
    assert!(!frame_shown(&mut vehicle, &HostedApp::Projected(provider))?);
    Ok(())
}

#[test]
fn closing_or_back_on_top_app_returns_to_home_without_exposing_locked_app_underneath() -> TestResult
{
    let top_provider = ProviderId::new("org.example.top/.Projected");
    let chat_hosted = HostedApp::Activity(chat_activity());
    let mut vehicle = vehicle_with_activities(Language::En)?;
    vehicle.screen.set_projected_apps(vec![ProjectedApp {
        provider: top_provider.clone(),
        label: "Top".to_owned(),
        icon: None,
        opens_full_screen: true,
        offers_home: false,
    }]);
    vehicle.screen.set_app_access(
        AppAccessPolicy::new().with(AppAccessKey::package("org.example.chat"), AppAccess::Locked),
    );
    vehicle.settle()?;

    vehicle.open_launcher()?;
    let chat_tag = activity_tag(&vehicle, &chat_activity());
    let chat_place = vehicle
        .screen
        .screens
        .activities
        .iter()
        .find(|(_, listed)| listed.name == chat_activity())
        .map_or_else(|| panic!("chat activity missing"), |(place, _)| place);
    assert!(vehicle.composes(&LauncherPart::LockedActivity(chat_place).tag()));
    vehicle.tap(&chat_tag)?;
    complete_unlock(&mut vehicle)?;
    assert!(frame_shown(&mut vehicle, &chat_hosted)?);

    let refused = vehicle
        .screen
        .apply_window_requests(vec![WindowRequest::OpenApp {
            app: top_provider.clone(),
            first_page: PageNumber::new(1),
        }]);
    assert_eq!(refused, []);
    vehicle.settle()?;
    assert!(frame_shown(
        &mut vehicle,
        &HostedApp::Projected(top_provider.clone())
    )?);
    assert!(!frame_shown(&mut vehicle, &chat_hosted)?);

    vehicle.screen.press_key(ShellKey::Back);
    vehicle.settle()?;
    assert!(vehicle.composes(&VehiclePart::Cards.tag()));
    assert!(!vehicle.composes(&VehiclePart::UnlockCard.tag()));
    assert!(!frame_shown(&mut vehicle, &chat_hosted)?);

    vehicle.open_launcher()?;
    vehicle.tap(&LauncherPart::OpenApp { last_used: 0 }.tag())?;
    complete_unlock(&mut vehicle)?;
    assert!(frame_shown(&mut vehicle, &chat_hosted)?);

    vehicle.open_launcher()?;
    let maps_tag = activity_tag(&vehicle, &maps_activity());
    vehicle.tap(&maps_tag)?;
    assert!(frame_shown(
        &mut vehicle,
        &HostedApp::Activity(maps_activity())
    )?);

    vehicle
        .screen
        .taps
        .launcher
        .send(LauncherAction::CloseApp(crate::ShellApp::Hosted(
            HostedApp::Activity(maps_activity()),
        )));
    vehicle.settle()?;
    assert!(vehicle.composes(&VehiclePart::Cards.tag()));
    assert!(!vehicle.composes(&VehiclePart::UnlockCard.tag()));
    assert!(!frame_shown(&mut vehicle, &chat_hosted)?);

    vehicle.open_launcher()?;
    vehicle.tap(&LauncherPart::OpenApp { last_used: 0 }.tag())?;
    complete_unlock(&mut vehicle)?;
    assert!(frame_shown(&mut vehicle, &chat_hosted)?);

    let refused = vehicle
        .screen
        .apply_window_requests(vec![WindowRequest::OpenApp {
            app: top_provider.clone(),
            first_page: PageNumber::new(2),
        }]);
    assert_eq!(refused, []);
    vehicle.settle()?;
    let refused = vehicle
        .screen
        .apply_window_requests(vec![WindowRequest::Close(ShellWindow::Page {
            app: top_provider,
            page: PageNumber::new(2),
        })]);
    assert_eq!(refused, []);
    vehicle.settle()?;
    assert!(vehicle.composes(&VehiclePart::Cards.tag()));
    assert!(!vehicle.composes(&VehiclePart::UnlockCard.tag()));
    assert!(!frame_shown(&mut vehicle, &chat_hosted)?);
    Ok(())
}

#[test]
fn closing_the_last_used_app_from_the_open_launcher_keeps_home_in_front_over_a_locked_app()
-> TestResult {
    let chat_hosted = HostedApp::Activity(chat_activity());
    let maps_hosted = HostedApp::Activity(maps_activity());
    let mut vehicle = vehicle_with_activities(Language::En)?;
    vehicle.screen.set_app_access(
        AppAccessPolicy::new().with(AppAccessKey::package("org.example.chat"), AppAccess::Locked),
    );
    vehicle.settle()?;

    vehicle.open_launcher()?;
    let chat_tag = activity_tag(&vehicle, &chat_activity());
    vehicle.tap(&chat_tag)?;
    complete_unlock(&mut vehicle)?;
    assert!(frame_shown(&mut vehicle, &chat_hosted)?);

    vehicle.open_launcher()?;
    let maps_tag = activity_tag(&vehicle, &maps_activity());
    vehicle.tap(&maps_tag)?;
    assert!(frame_shown(&mut vehicle, &maps_hosted)?);

    vehicle.open_launcher()?;
    vehicle.tap(&LauncherPart::CloseOpenApp { last_used: 0 }.tag())?;
    assert!(vehicle.composes(&LauncherPart::Card.tag()));
    assert!(vehicle.composes(&LauncherPart::OpenApp { last_used: 0 }.tag()));
    assert!(!vehicle.composes(&LauncherPart::OpenApp { last_used: 1 }.tag()));
    assert!(!vehicle.composes(&VehiclePart::UnlockCard.tag()));
    assert!(!frame_shown(&mut vehicle, &chat_hosted)?);

    vehicle.screen.press_key(ShellKey::Back);
    vehicle.settle()?;
    assert!(vehicle.composes(&VehiclePart::Cards.tag()));
    assert!(!vehicle.composes(&LauncherPart::Card.tag()));
    assert!(!vehicle.composes(&VehiclePart::UnlockCard.tag()));
    assert!(!frame_shown(&mut vehicle, &chat_hosted)?);
    assert!(!frame_shown(&mut vehicle, &maps_hosted)?);
    Ok(())
}
