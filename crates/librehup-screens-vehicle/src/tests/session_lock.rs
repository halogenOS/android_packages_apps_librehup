// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::rc::Rc;

use icu_locale_core::locale;
use lavashell_core::prelude::{State, View};
use lavashell_lucide as lucide;
use librehup_language::Language;
use librehup_projection_api::{ShellKey, UnlockKey, UnlockPromptState};
use librehup_screens_launcher::{LaunchableActivity, Part as LauncherPart};
use librehup_screens_taskbar::{Part as TaskbarPart, ScreenEdge, TaskbarDock};
use librehup_screens_templated_apps::TemplatedAppScreens;
use librehup_screens_test_support::{Screen, encloses, icon_outlines};
use librehup_screens_vehicle_home::{FixedCardContent, WindowContents};
use librehup_settings_core::{
    AppAccess, AppAccessKey, AppAccessPolicy, DisplaySettings, HourCycle, Settings, SettingsSource,
    TimeOfDay,
};
use librehup_shell_model::{
    ActivityName, HomeApp, HomeApps, HomeAppsChange, HostedApp, PageNumber, ProviderId, Shell,
    ShellWindow, WindowRequest,
};
use librehup_templated_apps::TemplatedAppId;
use librehup_vehicle_apps::{HomeAppsChoice, MeasurementSystem};

use super::hosted_windows::{
    TaggedWindow, bottom_bar_on_the_left, drawn, frame_of, gallery, later_card, open_podcasts,
    page, show_a_fixed_card_after_one_without_contents, vehicle_on_gallery_home,
};
use super::{
    Listed, RecordedCalls, SCREENS, TestResult, Vehicle, WIDE, card, default_keyboard,
    hosted_change, look, nothing_on_home,
};
use crate::unlock_overlay::UNLOCK_CONFIRMATION_HOLD;
use crate::{DeviceFormats, VehicleApps, VehiclePart, VehicleScreen};

fn chat_activity() -> ActivityName {
    ActivityName::new("org.example.chat", ".Main")
}

fn maps_activity() -> ActivityName {
    ActivityName::new("org.example.maps", ".Main")
}

fn notes_activity() -> ActivityName {
    ActivityName::new("org.example.notes", ".Main")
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

fn vehicle_with_activities(language: Language) -> Result<Vehicle, super::TestError> {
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
            LaunchableActivity {
                name: notes_activity(),
                label: "Notes".to_owned(),
                icon: None,
            },
        ],
        cards_on_home: nothing_on_home(),
        home_apps: HomeApps::new(),
    };
    Vehicle::listing_in_language(
        WIDE,
        DisplaySettings::default(),
        listed,
        lavashell_test_fixtures::facts(),
        language,
    )
}

#[test]
fn session_lock_gate_renders_frosted_card_floating_locked_bar_and_localized_copy() -> TestResult {
    let key_icon = lucide::KEY_ROUND.icon()?;
    let expected_key = icon_outlines(key_icon);
    let mut labels_by_language = Vec::new();

    for language in [Language::En, Language::De] {
        let mut vehicle = vehicle_with_activities(language)?;
        vehicle.screen.set_session_locked(true);
        vehicle.settle()?;

        let title_tag = VehiclePart::SessionLockTitle.tag().to_owned();
        let body_tag = VehiclePart::SessionLockBody.tag().to_owned();
        assert!(vehicle.screen.is_session_locked());
        assert!(vehicle.composes(&VehiclePart::SessionLockGate.tag()));
        assert!(vehicle.composes(&VehiclePart::SessionLockCard.tag()));
        assert!(vehicle.composes(&VehiclePart::SessionLockIcon.tag()));
        assert!(vehicle.composes(&title_tag));
        assert!(vehicle.composes(&body_tag));
        assert!(!vehicle.composes(&VehiclePart::Cards.tag()));
        assert!(!vehicle.composes(&LauncherPart::Card.tag()));
        assert!(!vehicle.composes(&VehiclePart::Keyboard.tag()));
        assert!(!vehicle.composes(&VehiclePart::UnlockCard.tag()));

        assert!(vehicle.composes(&TaskbarPart::LockIndicator.tag()));
        assert!(vehicle.composes(&TaskbarPart::LockDisc.tag()));
        assert!(vehicle.composes(&TaskbarPart::LockLabel.tag()));
        assert!(vehicle.composes(&TaskbarPart::Status.tag()));
        assert!(!vehicle.composes(&TaskbarPart::Launcher.tag()));
        assert!(!vehicle.composes(&TaskbarPart::Back.tag()));
        assert!(!vehicle.composes(&TaskbarPart::HomeSlots.tag()));
        assert!(!vehicle.composes(&TaskbarPart::MediaWell.tag()));

        assert_eq!(
            vehicle.shown.drawn_icon_paths(key_icon),
            expected_key,
            "{language:?}"
        );

        let title = vehicle.accessible_name(&title_tag)?;
        let body = vehicle.accessible_name(&body_tag)?;
        let bar_label = vehicle.accessible_name(&TaskbarPart::LockIndicator.tag())?;
        let gate_bounds = vehicle.bounds(&VehiclePart::SessionLockGate.tag())?;
        let gate_name = vehicle
            .shown
            .view()
            .accessibility()
            .nodes
            .values()
            .filter(|node| node.bounds == gate_bounds)
            .find_map(|node| node.name.clone());
        assert!(title.as_deref().is_some_and(|text| !text.trim().is_empty()));
        assert!(body.as_deref().is_some_and(|text| !text.trim().is_empty()));
        assert!(
            bar_label
                .as_deref()
                .is_some_and(|text| !text.trim().is_empty())
        );
        assert_eq!(gate_name, title);
        labels_by_language.push((title, body, bar_label));
    }
    assert_ne!(labels_by_language[0].0, labels_by_language[1].0);
    assert_ne!(labels_by_language[0].1, labels_by_language[1].1);
    assert_ne!(labels_by_language[0].2, labels_by_language[1].2);
    Ok(())
}

#[test]
fn starting_locked_shows_gate_on_frame_one_without_exposing_home_or_hosted_windows() -> TestResult {
    let settings =
        SettingsSource::new(Settings::new(bottom_bar_on_the_left(), default_keyboard()?));
    let home_apps = HomeAppsChoice::new(HomeApps::<HomeApp>::new(), |_| {});
    let available_homes = State::new(Vec::new());
    let recorded = RecordedCalls::default();
    let templated_app_screens = TemplatedAppScreens::new(&locale!("en"), Language::En)?;
    let screen = VehicleScreen::new(
        WIDE.projection()?,
        &settings,
        VehicleApps {
            apps: Vec::new(),
            activities: Vec::new(),
            templated_app_screens,
            cards_on_home: nothing_on_home(),
            home_apps: home_apps.clone(),
            available_homes,
        },
        DeviceFormats {
            hour_cycle: HourCycle::TwentyFourHour,
            units: MeasurementSystem::Metric,
            language: Language::En,
        },
        TimeOfDay::new(13, 5)?,
        look(),
        recorded.calls(),
    )?;

    let home_window = ShellWindow::Home(HostedApp::Projected(gallery()));
    let mut shell = Shell::new();
    shell.register_card(card(), 0, true)?;
    screen.set_shell(shell);
    screen.set_offered_homes(vec![gallery()]);
    home_apps.change(hosted_change(HomeAppsChange::Add(HostedApp::Projected(
        gallery(),
    ))));
    let content: Rc<dyn FixedCardContent> = Rc::new(TaggedWindow(drawn(&home_window)));
    screen.set_window_contents(WindowContents::from_iter([(home_window.clone(), content)]));
    screen.set_session_locked(true);
    screen.follow_home();

    let view = View::new(lavashell_test_fixtures::facts(), screen.composition());
    let mut shown = Screen::new(view, screen.viewport());
    let mut window_frames = screen.hosted_window_frames();

    shown.frame()?;

    assert!(screen.is_session_locked());
    assert!(
        shown
            .view()
            .bounds_of(&VehiclePart::SessionLockGate.tag())
            .is_some()
    );
    assert!(
        shown
            .view()
            .bounds_of(&VehiclePart::SessionLockCard.tag())
            .is_some()
    );
    assert!(
        shown
            .view()
            .bounds_of(&TaskbarPart::LockIndicator.tag())
            .is_some()
    );
    assert!(shown.view().bounds_of(&VehiclePart::Cards.tag()).is_none());
    assert!(shown.view().bounds_of(&drawn(&home_window)).is_none());
    assert!(
        shown
            .view()
            .bounds_of(&TaskbarPart::Launcher.tag())
            .is_none()
    );
    let frames = window_frames.frames_in(shown.view())?;
    assert!(frames.iter().all(|frame| !frame.shown), "{frames:?}");
    Ok(())
}

#[test]
fn session_lock_hides_hosted_windows_and_restores_them_immediately_on_unlock() -> TestResult {
    let mut vehicle = vehicle_on_gallery_home(WIDE)?;
    show_a_fixed_card_after_one_without_contents(&mut vehicle)?;
    let home = ShellWindow::Home(HostedApp::Projected(gallery()));
    let card_window = ShellWindow::Card(later_card());
    let app_page = page(1);

    assert!(frame_of(&mut vehicle, &home)?.shown);
    assert!(frame_of(&mut vehicle, &card_window)?.shown);

    open_podcasts(&mut vehicle)?;
    assert!(frame_of(&mut vehicle, &app_page)?.shown);
    assert!(!frame_of(&mut vehicle, &home)?.shown);
    assert!(!frame_of(&mut vehicle, &card_window)?.shown);

    vehicle.screen.set_session_locked(true);
    vehicle.settle()?;

    assert!(vehicle.composes(&VehiclePart::SessionLockCard.tag()));
    assert!(!vehicle.composes(&drawn(&app_page)));
    assert!(!vehicle.composes(&drawn(&home)));
    assert!(!vehicle.composes(&drawn(&card_window)));
    assert!(!vehicle.composes(&VehiclePart::Cards.tag()));
    assert!(!frame_of(&mut vehicle, &home)?.shown);
    assert!(!frame_of(&mut vehicle, &card_window)?.shown);
    assert!(!frame_of(&mut vehicle, &app_page)?.shown);

    let floating_depth = ScreenEdge::Bottom.covered(TaskbarDock::Floating).bottom;
    let thickness = ScreenEdge::Bottom.covered(TaskbarDock::Docked).bottom;
    let floating_margin = (floating_depth - thickness) / 2.0;
    let content = WIDE.content()?;
    let island = vehicle.bounds(&TaskbarPart::Island.tag())?;
    assert_eq!(island.height, thickness);
    assert_eq!(island.x, content.x + floating_margin);
    assert_eq!(
        island.y + island.height,
        content.y + content.height - floating_margin
    );

    let card_bounds = vehicle.bounds(&VehiclePart::SessionLockCard.tag())?;
    assert!(card_bounds.y + card_bounds.height <= island.y);
    assert!(encloses(content, card_bounds));

    vehicle.screen.set_session_locked(false);
    vehicle.settle()?;

    assert!(!vehicle.screen.is_session_locked());
    assert!(!vehicle.composes(&VehiclePart::SessionLockGate.tag()));
    assert!(!vehicle.composes(&TaskbarPart::LockIndicator.tag()));
    assert!(vehicle.composes(&TaskbarPart::Launcher.tag()));
    assert!(frame_of(&mut vehicle, &app_page)?.shown);
    Ok(())
}

#[test]
fn session_lock_dismisses_open_overlays_and_ignores_keys_until_unlocked() -> TestResult {
    let mut vehicle = vehicle_with_activities(Language::En)?;
    vehicle.screen.set_app_access(
        AppAccessPolicy::new().with(AppAccessKey::package("org.example.chat"), AppAccess::Locked),
    );
    vehicle.settle()?;

    vehicle.open_launcher()?;
    let chat_tag = activity_tag(&vehicle, &chat_activity());
    vehicle.tap(&chat_tag)?;
    assert!(vehicle.composes(&VehiclePart::UnlockCard.tag()));
    assert_eq!(
        vehicle.unlock_prompts.borrow().last().copied(),
        Some(UnlockPromptState::Active)
    );

    vehicle.screen.set_session_locked(true);
    vehicle.settle()?;

    assert!(vehicle.composes(&VehiclePart::SessionLockCard.tag()));
    assert!(!vehicle.composes(&VehiclePart::UnlockCard.tag()));
    assert!(!vehicle.composes(&LauncherPart::Card.tag()));
    assert_eq!(
        vehicle.unlock_prompts.borrow().last().copied(),
        Some(UnlockPromptState::Inactive)
    );

    assert!(!vehicle.screen.press_unlock_key(UnlockKey::Previous));
    assert!(!vehicle.screen.press_unlock_key(UnlockKey::Next));
    vehicle.screen.press_key(ShellKey::Back);
    vehicle.screen.press_key(ShellKey::NowPlaying);
    vehicle.settle()?;
    assert_eq!(vehicle.now_playing_opened.get(), 0);
    assert!(vehicle.composes(&VehiclePart::SessionLockCard.tag()));

    vehicle.screen.set_session_locked(false);
    vehicle.settle()?;
    assert!(!vehicle.composes(&VehiclePart::SessionLockCard.tag()));
    assert!(vehicle.composes(&VehiclePart::Cards.tag()));
    Ok(())
}

#[test]
fn programmatic_app_opens_and_window_requests_are_ignored_while_locked_and_not_deferred()
-> TestResult {
    let mut vehicle = vehicle_on_gallery_home(WIDE)?;
    let shown_provider = card().provider().clone();
    let locked_provider = ProviderId::new("org.example.locked/.Projected");
    let shown_templated = TemplatedAppId::new("org.example.maps", ".CarService");
    let locked_templated = TemplatedAppId::new("org.example.chat", ".CarService");

    vehicle.screen.set_app_access(AppAccessPolicy::from_rules([
        (
            AppAccessKey::provider(locked_provider.clone()),
            AppAccess::Locked,
        ),
        (AppAccessKey::package("org.example.chat"), AppAccess::Locked),
    ]));
    vehicle.screen.set_session_locked(true);
    vehicle.settle()?;
    vehicle.unlock_prompts.borrow_mut().clear();

    vehicle.screen.open_projected_app(shown_provider.clone());
    vehicle.screen.open_projected_app(locked_provider.clone());
    vehicle.screen.open_templated_app(shown_templated);
    vehicle.screen.open_templated_app(locked_templated);
    let errors = vehicle.screen.apply_window_requests(vec![
        WindowRequest::OpenApp {
            app: shown_provider,
            first_page: PageNumber::new(1),
        },
        WindowRequest::OpenApp {
            app: locked_provider,
            first_page: PageNumber::new(1),
        },
        WindowRequest::ShowLauncher,
    ]);
    assert!(errors.is_empty(), "{errors:?}");
    vehicle.settle()?;

    assert!(vehicle.projected_opened.borrow().is_empty());
    assert!(vehicle.tasks_started.borrow().is_empty());
    assert!(vehicle.unlock_prompts.borrow().is_empty());
    assert!(!vehicle.composes(&VehiclePart::UnlockCard.tag()));
    assert!(!vehicle.composes(&LauncherPart::Card.tag()));
    assert!(vehicle.screen.shown_templated_apps().get().is_empty());
    assert!(vehicle.composes(&VehiclePart::SessionLockCard.tag()));

    vehicle.screen.set_session_locked(false);
    vehicle.settle()?;

    assert!(!vehicle.composes(&VehiclePart::UnlockCard.tag()));
    assert!(!vehicle.composes(&LauncherPart::Card.tag()));
    assert!(!vehicle.composes(&drawn(&page(1))));
    assert!(vehicle.projected_opened.borrow().is_empty());
    assert!(vehicle.tasks_started.borrow().is_empty());
    assert!(vehicle.unlock_prompts.borrow().is_empty());
    assert!(vehicle.screen.shown_templated_apps().get().is_empty());
    assert!(vehicle.composes(&VehiclePart::Cards.tag()));
    Ok(())
}

#[test]
fn tapping_positions_of_home_launcher_and_apps_under_lock_gate_activates_nothing() -> TestResult {
    let mut vehicle = vehicle_with_activities(Language::En)?;
    let launcher_button_center = vehicle.bounds(&TaskbarPart::Launcher.tag())?.center();
    let cards_center = vehicle.bounds(&VehiclePart::Cards.tag())?.center();

    vehicle.open_launcher()?;
    let chat_tag = activity_tag(&vehicle, &chat_activity());
    let maps_tag = activity_tag(&vehicle, &maps_activity());
    let chat_center = vehicle.bounds(&chat_tag)?.center();
    let maps_center = vehicle.bounds(&maps_tag)?.center();

    vehicle.screen.set_session_locked(true);
    vehicle.settle()?;

    for point in [
        launcher_button_center,
        cards_center,
        chat_center,
        maps_center,
    ] {
        vehicle.shown.tap_at(point);
        vehicle.settle()?;
    }

    assert!(vehicle.composes(&VehiclePart::SessionLockGate.tag()));
    assert!(vehicle.composes(&VehiclePart::SessionLockCard.tag()));
    assert!(!vehicle.composes(&LauncherPart::Card.tag()));
    assert!(!vehicle.composes(&VehiclePart::UnlockCard.tag()));
    assert!(vehicle.projected_opened.borrow().is_empty());
    assert!(vehicle.tasks_started.borrow().is_empty());
    assert_eq!(vehicle.now_playing_opened.get(), 0);

    vehicle.screen.set_session_locked(false);
    vehicle.settle()?;
    assert!(!vehicle.composes(&LauncherPart::Card.tag()));
    assert!(!vehicle.composes(&VehiclePart::UnlockCard.tag()));
    assert!(vehicle.composes(&VehiclePart::Cards.tag()));
    Ok(())
}

#[test]
fn session_lock_card_fits_every_screen_geometry() -> TestResult {
    for video in SCREENS {
        let mut vehicle = Vehicle::new(video, DisplaySettings::default())?;
        vehicle.screen.set_session_locked(true);
        vehicle.settle()?;

        let content = video.content()?;
        let card_bounds = vehicle.bounds(&VehiclePart::SessionLockCard.tag())?;
        assert!(encloses(content, card_bounds), "{video:?}: {card_bounds:?}");
    }
    Ok(())
}

#[test]
fn lock_all_locks_all_non_hidden_apps_while_preserving_hidden_and_underlying_rules() -> TestResult {
    let mut vehicle = vehicle_with_activities(Language::En)?;
    let chat_tag = activity_tag(&vehicle, &chat_activity());
    let maps_tag = activity_tag(&vehicle, &maps_activity());
    let notes_tag = activity_tag(&vehicle, &notes_activity());

    let base = AppAccessPolicy::from_rules([
        (AppAccessKey::package("org.example.chat"), AppAccess::Locked),
        (
            AppAccessKey::package("org.example.notes"),
            AppAccess::Hidden,
        ),
    ]);
    let lock_all = base.with_lock_all(true);
    vehicle.screen.set_app_access(lock_all);
    vehicle.settle()?;

    vehicle.open_launcher()?;
    assert!(vehicle.composes(&chat_tag));
    assert!(vehicle.composes(&maps_tag));
    assert!(!vehicle.composes(&notes_tag));

    vehicle.tap(&maps_tag)?;
    assert!(vehicle.composes(&VehiclePart::UnlockCard.tag()));
    assert!(vehicle.screen.press_unlock_key(UnlockKey::Previous));
    assert!(vehicle.screen.press_unlock_key(UnlockKey::Next));
    vehicle.screen.advance(UNLOCK_CONFIRMATION_HOLD);
    vehicle.settle()?;
    assert!(!vehicle.composes(&VehiclePart::UnlockCard.tag()));
    assert!(
        frame_of(
            &mut vehicle,
            &ShellWindow::Page {
                app: HostedApp::Activity(maps_activity()),
                page: crate::windows::ACTIVITY_PAGE,
            },
        )?
        .shown
    );

    vehicle.screen.set_app_access(base);
    vehicle.settle()?;
    vehicle.open_launcher()?;
    assert!(!vehicle.composes(&notes_tag));
    vehicle.tap(&chat_tag)?;
    assert!(vehicle.composes(&VehiclePart::UnlockCard.tag()));
    vehicle.screen.press_key(ShellKey::Back);
    vehicle.settle()?;
    assert!(!vehicle.composes(&VehiclePart::UnlockCard.tag()));

    vehicle.tap(&maps_tag)?;
    assert!(!vehicle.composes(&VehiclePart::UnlockCard.tag()));
    Ok(())
}
