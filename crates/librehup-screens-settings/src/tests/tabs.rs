// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::borrow::Cow;
use std::time::Duration;

use lavashell_core::prelude::{ColorScheme, Insets};
use lavashell_core::view::InputEvent;
use lavashell_keyboard::ShippedLayouts;
use librehup_language::Language;
use librehup_screens_controls::{STATE_CHANGE, matching};
use librehup_settings_core::{
    DisplayChange, IntegrationsAction, IntegrationsStatus, KeyboardChange, KeyboardLayout,
    KeyboardPosition, MediaAccess, SettingsChange, ThemedIconsReport, VehicleCertificateState,
};
use librehup_shell_model::{
    ActivityName, CardId, CardName, HomeApp, HomeApps, HostedApp, ProviderId, RememberedHomeApps,
};
use librehup_vehicle_apps::{AvailableHomeApp, OfferedCard};

use super::{Shown, TALL, TestError, TestResult, display_state};
use crate::action::SettingsAction;
use crate::choice::{ChoiceOption, ChoiceSetting, SwitchSetting};
use crate::layouts::{layout_name, layout_status};
use crate::part::Part;
use crate::tab::{SettingsTab, ShownPage};
use crate::words::Words;
use crate::{SettingsState, ShownCard};

fn state_on(shown: ShownPage) -> Result<SettingsState, TestError> {
    Ok(SettingsState {
        shown,
        ..display_state(Insets::default())?
    })
}

fn show(state: SettingsState) -> Result<Shown, TestError> {
    Shown::showing(state, TALL, ColorScheme::Light)
}

fn tap(shown: &mut Shown, part: &Part) -> Result<Vec<SettingsAction>, TestError> {
    shown.screen.tap(&part.tag())?;
    Ok(shown.sent.take())
}

fn composes(shown: &Shown, part: &Part) -> bool {
    shown.screen.view().bounds_of(&part.tag()).is_some()
}

fn selected(shown: &Shown, part: &Part) -> Result<Option<bool>, TestError> {
    let bounds = shown.bounds(part)?;
    let nodes = shown.screen.view().accessibility().nodes.values();
    Ok((nodes.filter(|node| node.bounds == bounds)).find_map(|node| node.state.selected))
}

fn keyboard_change(change: KeyboardChange) -> SettingsAction {
    SettingsAction::Change(SettingsChange::Keyboard(change))
}

fn layout(shipped: &lavashell_keyboard::Layout) -> KeyboardLayout {
    KeyboardLayout::new(shipped.id)
}

fn projected(name: &str) -> HomeApp {
    HomeApp::Hosted(HostedApp::Projected(ProviderId::new(name)))
}

fn available(app: &HomeApp, name: &str) -> AvailableHomeApp {
    AvailableHomeApp {
        app: app.clone(),
        name: name.to_owned(),
        icon: None,
    }
}

#[test]
fn a_tap_on_a_tab_asks_to_show_it_and_the_shown_tab_is_selected() -> TestResult {
    for open in SettingsTab::ranked() {
        let mut shown = show(state_on(ShownPage::Tab(open))?)?;
        for tab in SettingsTab::ranked() {
            assert!(composes(&shown, &Part::Tab(tab)), "{tab:?}");
            assert_eq!(
                selected(&shown, &Part::Tab(tab))?,
                Some(tab == open),
                "{tab:?} while {open:?} is open"
            );
            if tab != open {
                let sent = tap(&mut shown, &Part::Tab(tab))?;
                assert_eq!(sent, [SettingsAction::Show(ShownPage::Tab(tab))]);
            }
        }
    }
    Ok(())
}

#[test]
fn the_themed_icons_switch_shows_only_while_the_launcher_does_not_answer() -> TestResult {
    let switch = Part::Switch(SwitchSetting::ThemedIcons);
    let answered = show(state_on(ShownPage::Tab(SettingsTab::Display))?)?;
    assert!(!composes(&answered, &switch));

    let mut unanswered = show(SettingsState {
        themed_icons: ThemedIconsReport::NoAnswer,
        ..state_on(ShownPage::Tab(SettingsTab::Display))?
    })?;
    assert_eq!(
        tap(&mut unanswered, &switch)?,
        [SettingsAction::Change(SettingsChange::Display(
            DisplayChange::ThemedIcons(true)
        ))]
    );
    Ok(())
}

#[test]
fn the_keyboard_tab_lists_the_preferred_layout_first_without_a_remove_button() -> TestResult {
    let mut state = state_on(ShownPage::Tab(SettingsTab::Keyboard))?;
    let (english, german) = (
        layout(ShippedLayouts::EN_QWERTY),
        layout(ShippedLayouts::DE_QWERTZ),
    );
    state.settings = state
        .settings
        .with(SettingsChange::Keyboard(KeyboardChange::AddLayout(
            german.clone(),
        )))?;
    let mut shown = show(state)?;

    let english_row = shown.bounds(&Part::Layout(english.clone()))?;
    let german_row = shown.bounds(&Part::Layout(german.clone()))?;
    assert!(english_row.y < german_row.y);
    assert!(!composes(&shown, &Part::RemoveLayout(english)));
    assert_eq!(
        tap(&mut shown, &Part::RemoveLayout(german.clone()))?,
        [keyboard_change(KeyboardChange::RemoveLayout(
            german.clone()
        ))]
    );
    let prefer = Part::Layout(german.clone());
    shown.screen.tap(&format!("{}-tap", prefer.tag()))?;
    assert_eq!(
        shown.sent.take(),
        [keyboard_change(KeyboardChange::PreferLayout(german))]
    );
    assert_eq!(
        tap(&mut shown, &Part::AddLayout)?,
        [SettingsAction::Show(ShownPage::AddLayout)]
    );
    Ok(())
}

#[test]
fn each_layout_row_shows_its_arrangement_and_the_region_only_where_it_tells_layouts_apart()
-> TestResult {
    let mut state = state_on(ShownPage::Tab(SettingsTab::Keyboard))?;
    let (english, german) = (
        layout(ShippedLayouts::EN_QWERTY),
        layout(ShippedLayouts::DE_QWERTZ),
    );
    state.settings = state
        .settings
        .with(SettingsChange::Keyboard(KeyboardChange::AddLayout(german)))?;
    let added = show(state)?;
    assert!(composes(&added, &Part::Layout(english)));
    let texts = added.texts();
    assert!(texts.iter().any(|text| text == "QWERTY"), "{texts:?}");
    assert!(
        texts.iter().any(|text| text.ends_with(" QWERTZ")),
        "{texts:?}"
    );

    let addable = show(state_on(ShownPage::AddLayout)?)?;
    let texts = addable.texts();
    assert!(
        texts.iter().any(|text| text.ends_with(" QWERTY · GB")),
        "{texts:?}"
    );
    Ok(())
}

#[test]
fn a_layout_status_names_the_region_only_of_layouts_alike_in_name_and_arrangement() {
    let status = |shipped: &lavashell_keyboard::Layout| layout_status(&layout(shipped));
    assert_eq!(status(ShippedLayouts::EN_QWERTY).as_deref(), Some("QWERTY"));
    assert_eq!(
        status(ShippedLayouts::EN_IN_QWERTY).as_deref(),
        Some("QWERTY · IN")
    );
    assert_eq!(
        status(ShippedLayouts::DE_CH_SWISS).as_deref(),
        Some("Swiss")
    );
    assert_eq!(layout_status(&KeyboardLayout::new("xx-unknown")), None);
}

#[test]
fn the_keyboard_tab_switches_and_position_send_their_changes() -> TestResult {
    let mut shown = show(state_on(ShownPage::Tab(SettingsTab::Keyboard))?)?;
    let cases = [
        (
            Part::Switch(SwitchSetting::AutomaticCapitals),
            KeyboardChange::AutomaticCapitals(false),
        ),
        (
            Part::Switch(SwitchSetting::KeyPreview),
            KeyboardChange::KeyPreview(false),
        ),
        (
            Part::Option(ChoiceOption::KeyboardPosition(KeyboardPosition::DriverSide)),
            KeyboardChange::Position(KeyboardPosition::DriverSide),
        ),
    ];
    for (part, change) in cases {
        assert_eq!(
            tap(&mut shown, &part)?,
            [keyboard_change(change)],
            "{part:?}"
        );
    }
    assert!(composes(
        &shown,
        &Part::Row(ChoiceSetting::KeyboardPosition)
    ));
    Ok(())
}

#[test]
fn the_page_of_layouts_to_add_lists_only_those_not_added_and_goes_back() -> TestResult {
    let mut shown = show(state_on(ShownPage::AddLayout)?)?;
    let (english, british) = (
        layout(ShippedLayouts::EN_QWERTY),
        layout(ShippedLayouts::EN_GB_QWERTY),
    );

    assert!(!composes(&shown, &Part::AddableLayout(english)));
    assert_eq!(
        tap(&mut shown, &Part::AddableLayout(british.clone()))?,
        [SettingsAction::AddLayout(british)]
    );
    let back = Part::Back;
    shown.screen.tap(&format!("{}-tap", back.tag()))?;
    assert_eq!(
        shown.sent.take(),
        [SettingsAction::Show(ShownPage::Tab(SettingsTab::Keyboard))]
    );
    Ok(())
}

#[test]
fn the_home_tab_marks_the_app_home_holds_and_sends_each_home_change() -> TestResult {
    let (maps, music, radio) = (
        projected("org.example.maps"),
        projected("org.example.music"),
        HomeApp::Hosted(HostedApp::Activity(ActivityName::new(
            "org.example.radio",
            "org.example.Radio",
        ))),
    );
    let apps = HomeApps::restored(RememberedHomeApps {
        listed: vec![maps.clone(), music.clone()],
        removed: vec![radio.clone()],
        active: Some(music.clone()),
        hidden: false,
    });
    let card = OfferedCard {
        id: CardId::new(ProviderId::new("app:vitals"), CardName::new("vitals")),
        name: "Vitals",
    };
    let mut state = state_on(ShownPage::Tab(SettingsTab::Home))?;
    state.home.apps = apps;
    state.home.available = vec![
        available(&maps, "Maps"),
        available(&music, "Music"),
        available(&radio, "Radio"),
    ];
    state.home.cards = vec![ShownCard {
        card: card.clone(),
        on_home: false,
    }];
    let mut shown = show(state)?;

    let select = format!("{}-tap", Part::HomeApp(maps.clone()).tag());
    shown.screen.tap(&select)?;
    assert_eq!(
        shown.sent.take(),
        [SettingsAction::Home(
            librehup_shell_model::HomeAppsChange::Select(maps.clone())
        )]
    );
    assert!(
        shown
            .screen
            .view()
            .bounds_of(&format!("{}-tap", Part::HomeApp(music.clone()).tag()))
            .is_none(),
        "the app home holds is already chosen"
    );
    assert_eq!(
        tap(&mut shown, &Part::RemoveHomeApp(music.clone()))?,
        [SettingsAction::Home(
            librehup_shell_model::HomeAppsChange::Remove(music)
        )]
    );
    assert_eq!(
        tap(&mut shown, &Part::AddHomeApp(radio.clone()))?,
        [SettingsAction::Home(
            librehup_shell_model::HomeAppsChange::Add(radio)
        )]
    );
    assert_eq!(
        tap(&mut shown, &Part::Switch(SwitchSetting::HomeAppShown))?,
        [SettingsAction::Home(
            librehup_shell_model::HomeAppsChange::Hide
        )]
    );
    assert_eq!(
        tap(&mut shown, &Part::Card(card.id.clone()))?,
        [SettingsAction::SetCard {
            card: card.id,
            on: true
        }]
    );
    Ok(())
}

#[test]
fn the_home_tab_says_so_when_no_app_can_be_home() -> TestResult {
    let shown = show(state_on(ShownPage::Tab(SettingsTab::Home))?)?;
    assert!(composes(&shown, &Part::NoHomeApps));
    Ok(())
}

#[test]
fn the_home_tab_offers_newly_discovered_unpinned_home_apps_to_add() -> TestResult {
    let transit = projected("org.example.transit");
    let mut state = state_on(ShownPage::Tab(SettingsTab::Home))?;
    state.home.apps = HomeApps::new();
    state.home.available = vec![available(&transit, "Transit")];
    let mut shown = show(state)?;

    assert!(!composes(&shown, &Part::NoHomeApps));
    assert!(!composes(&shown, &Part::RemoveHomeApp(transit.clone())));
    assert_eq!(
        tap(&mut shown, &Part::AddHomeApp(transit.clone()))?,
        [SettingsAction::Home(
            librehup_shell_model::HomeAppsChange::Add(transit)
        )]
    );
    Ok(())
}

#[test]
fn the_integrations_tab_offers_only_the_actions_that_fit_what_the_device_reports() -> TestResult {
    let unknown = show(state_on(ShownPage::Tab(SettingsTab::Integrations))?)?;
    for part in [
        Part::NotifyDevice,
        Part::CheckVehicleCertificate,
        Part::SetUpOnDevice,
    ] {
        assert!(!composes(&unknown, &part), "{part:?}");
    }
    assert!(composes(&unknown, &Part::Notifications));
    assert!(composes(&unknown, &Part::VehicleCertificate));

    let mut state = state_on(ShownPage::Tab(SettingsTab::Integrations))?;
    state.integrations = IntegrationsStatus {
        media_access: Some(MediaAccess::NotGranted),
        vehicle_certificate: Some(VehicleCertificateState::Failed {
            updates_allowed: true,
        }),
    };
    let mut off = show(state.clone())?;
    assert_eq!(
        tap(&mut off, &Part::NotifyDevice)?,
        [SettingsAction::Integrations(
            IntegrationsAction::NotifyDeviceForMediaAccess
        )]
    );
    assert_eq!(
        tap(&mut off, &Part::CheckVehicleCertificate)?,
        [SettingsAction::Integrations(
            IntegrationsAction::CheckVehicleCertificate
        )]
    );

    state.integrations = IntegrationsStatus {
        media_access: Some(MediaAccess::Granted),
        vehicle_certificate: Some(VehicleCertificateState::Declined),
    };
    let on = show(state.clone())?;
    assert!(!composes(&on, &Part::NotifyDevice));
    assert!(!composes(&on, &Part::CheckVehicleCertificate));
    assert!(composes(&on, &Part::SetUpOnDevice));

    state.integrations.vehicle_certificate = Some(VehicleCertificateState::Failed {
        updates_allowed: false,
    });
    let failed_without_consent = show(state)?;
    assert!(!composes(
        &failed_without_consent,
        &Part::CheckVehicleCertificate
    ));
    Ok(())
}

#[test]
fn a_certificate_the_vehicle_rejected_says_so_and_offers_what_fits_the_consent() -> TestResult {
    let rejected = Words::of(Language::En).vehicle_certificate_rejected;
    for (updates_allowed, offered, other) in [
        (true, Part::CheckVehicleCertificate, Part::SetUpOnDevice),
        (false, Part::SetUpOnDevice, Part::CheckVehicleCertificate),
    ] {
        let mut state = state_on(ShownPage::Tab(SettingsTab::Integrations))?;
        state.integrations.vehicle_certificate =
            Some(VehicleCertificateState::RejectedByVehicle { updates_allowed });
        let shown = show(state)?;
        assert!(
            shown.texts().iter().any(|text| text == rejected),
            "{updates_allowed}"
        );
        assert!(composes(&shown, &offered), "{updates_allowed}");
        assert!(!composes(&shown, &other), "{updates_allowed}");
    }
    Ok(())
}

#[test]
fn the_shipped_layouts_open_with_the_first_one_that_lavashell_ships() {
    let layouts = crate::shipped_keyboard_layouts();
    assert_eq!(layouts.first(), Some(&layout(ShippedLayouts::EN_QWERTY)));
    assert_eq!(layouts.len(), ShippedLayouts::ALL.len());
    for shipped in &layouts {
        assert!(
            ShippedLayouts::find(shipped.as_str()).is_some(),
            "{shipped:?}"
        );
    }
}

fn addable_layouts() -> Result<Vec<KeyboardLayout>, TestError> {
    let keyboard = display_state(Insets::default())?
        .settings
        .keyboard()
        .clone();
    Ok((keyboard.offered_layouts().iter())
        .filter(|layout| !keyboard.added_layouts().contains(layout))
        .cloned()
        .collect())
}

fn labels(layout: &KeyboardLayout) -> Vec<Cow<'_, str>> {
    let name = Cow::Borrowed(layout_name(layout));
    let status = layout_status(layout).map(Cow::Owned);
    [Some(name), status].into_iter().flatten().collect()
}

fn two_unalike_addable_layouts() -> Result<(KeyboardLayout, KeyboardLayout), TestError> {
    let addable = addable_layouts()?;
    let first = addable.first().cloned().ok_or(TestError::NoLayout)?;
    let unalike =
        (addable.iter()).find(|layout| matching([*layout], layout_name(&first), labels).is_empty());
    Ok((first.clone(), unalike.cloned().ok_or(TestError::NoLayout)?))
}

#[test]
fn the_layout_search_keeps_the_layouts_that_match_and_the_clear_button_brings_back_all()
-> TestResult {
    let (wanted, other) = two_unalike_addable_layouts()?;
    let mut shown = show(state_on(ShownPage::AddLayout)?)?;
    assert!(composes(&shown, &Part::AddableLayout(other.clone())));
    assert!(!composes(&shown, &Part::LayoutSearchClear));

    shown.screen.tap(&Part::LayoutSearch.tag())?;
    shown
        .screen
        .input(InputEvent::Text(layout_name(&wanted).to_owned()));
    shown.screen.settle(Duration::ZERO)?;

    assert!(composes(&shown, &Part::AddableLayout(wanted.clone())));
    assert!(!composes(&shown, &Part::AddableLayout(other.clone())));
    assert!(!composes(&shown, &Part::NoMatchingLayouts));

    shown.screen.tap(&Part::LayoutSearchClear.tag())?;
    shown.screen.settle(Duration::ZERO)?;
    assert!(composes(&shown, &Part::AddableLayout(other)));
    assert!(!composes(&shown, &Part::LayoutSearchClear));
    Ok(())
}

#[test]
fn a_layout_search_that_matches_nothing_says_so() -> TestResult {
    let mut shown = show(state_on(ShownPage::AddLayout)?)?;
    shown.screen.tap(&Part::LayoutSearch.tag())?;
    shown.screen.input(InputEvent::Text("zqxjv".to_owned()));
    shown.screen.settle(Duration::ZERO)?;
    assert!(composes(&shown, &Part::NoMatchingLayouts));
    Ok(())
}

#[test]
fn the_layout_search_keeps_the_layouts_whose_status_matches() -> TestResult {
    let addable = addable_layouts()?;
    let typed = (addable.iter())
        .find_map(layout_status)
        .ok_or(TestError::NoLayout)?
        .to_lowercase();
    let mut shown = show(state_on(ShownPage::AddLayout)?)?;
    shown.screen.tap(&Part::LayoutSearch.tag())?;
    shown.screen.input(InputEvent::Text(typed.clone()));
    shown.screen.settle(Duration::ZERO)?;

    let kept = (addable.iter())
        .filter(|layout| composes(&shown, &Part::AddableLayout((*layout).clone())))
        .count();
    assert!(kept > 0 && kept < addable.len(), "kept {kept} of all");
    for layout in &addable {
        if layout_status(layout).is_some_and(|status| status.to_lowercase() == typed) {
            assert!(
                composes(&shown, &Part::AddableLayout(layout.clone())),
                "{layout:?} has the status that was typed"
            );
        }
    }
    Ok(())
}

#[test]
fn the_layout_search_starts_empty_when_the_page_opens_again() -> TestResult {
    let (wanted, other) = two_unalike_addable_layouts()?;
    let mut shown = show(state_on(ShownPage::AddLayout)?)?;
    shown.screen.tap(&Part::LayoutSearch.tag())?;
    shown
        .screen
        .input(InputEvent::Text(layout_name(&wanted).to_owned()));
    shown.screen.settle(Duration::ZERO)?;
    assert!(composes(&shown, &Part::LayoutSearchClear));

    shown.screen.tap(&Part::Back.tag())?;
    shown.screen.settle(STATE_CHANGE)?;
    assert!(composes(&shown, &Part::AddLayout));
    shown.screen.tap(&Part::AddLayout.tag())?;
    shown.screen.settle(STATE_CHANGE)?;

    assert!(!composes(&shown, &Part::LayoutSearchClear));
    assert!(composes(&shown, &Part::AddableLayout(other)));
    Ok(())
}
