// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_keyboard::ShippedLayouts;
use librehup_projection_api::ShellKey;
use librehup_screens_launcher::{LaunchableActivity, MenuEntry};
use librehup_screens_settings::{Part as SettingsPart, SettingsTab, SwitchSetting};
use librehup_screens_taskbar::Part as TaskbarPart;
use librehup_settings_core::{
    AppAccess, AppAccessKey, AppAccessPolicy, DisplaySettings, IntegrationsAction,
    IntegrationsStatus, KeyboardLayout, MediaAccess, VehicleCertificateState,
};
use librehup_shell_model::{
    ActivityName, HomeApp, HomeApps, HomeAppsChange, HostedApp, IncludedAppKey, ShellWindow,
};

use super::hosted_activities::gallery;
use super::{
    Listed, SETTINGS, TestError, TestResult, Vehicle, WIDE, card, hosted_change, menu_entry,
    nothing_on_home,
};
use crate::VehiclePart;

fn open_tab(vehicle: &mut Vehicle, tab: SettingsTab) -> TestResult {
    vehicle.open_settings()?;
    vehicle.tap(&SettingsPart::Tab(tab).tag())
}

fn vehicle_with_gallery_at_home() -> Result<Vehicle, TestError> {
    let mut home_apps = HomeApps::new();
    let listed = home_apps.apply(hosted_change(HomeAppsChange::Add(HostedApp::Activity(
        gallery(),
    ))));
    assert!(listed);
    let listed = Listed {
        apps: Vec::new(),
        activities: vec![LaunchableActivity {
            name: gallery(),
            label: "Gallery".to_owned(),
            icon: None,
        }],
        cards_on_home: nothing_on_home(),
        home_apps,
    };
    let mut vehicle = Vehicle::listing(WIDE, DisplaySettings::default(), listed)?;
    vehicle.settle()?;
    Ok(vehicle)
}

#[test]
fn a_switch_on_the_display_tab_changes_the_settings_the_vehicle_screen_follows() -> TestResult {
    let mut vehicle = Vehicle::at_home()?;
    open_tab(&mut vehicle, SettingsTab::Display)?;

    vehicle.tap(&SettingsPart::Switch(SwitchSetting::ThemedIcons).tag())?;

    assert!(vehicle.settings.current().display().themed_icons());
    assert!(vehicle.refused.borrow().is_empty());
    Ok(())
}

#[test]
fn a_layout_added_on_the_keyboard_tab_joins_the_keyboard_of_the_vehicle() -> TestResult {
    let mut vehicle = Vehicle::at_home()?;
    open_tab(&mut vehicle, SettingsTab::Keyboard)?;
    let british = KeyboardLayout::new(ShippedLayouts::EN_GB_QWERTY.id);

    vehicle.tap(&SettingsPart::AddLayout.tag())?;
    vehicle.tap(&SettingsPart::AddableLayout(british.clone()).tag())?;

    let keyboard = vehicle.settings.current().keyboard().clone();
    assert!(keyboard.added_layouts().contains(&british));
    assert!(vehicle.composes(&SettingsPart::Layout(british).tag()));
    assert!(vehicle.refused.borrow().is_empty());
    Ok(())
}

#[test]
fn back_from_the_layouts_to_add_shows_the_keyboard_tab_and_back_from_there_closes_settings()
-> TestResult {
    let mut vehicle = Vehicle::at_home()?;
    open_tab(&mut vehicle, SettingsTab::Keyboard)?;
    vehicle.tap(&SettingsPart::AddLayout.tag())?;
    assert!(vehicle.composes(&SettingsPart::Back.tag()));

    vehicle.screen.press_key(ShellKey::Back);
    vehicle.settle()?;

    assert!(!vehicle.composes(&SettingsPart::Back.tag()));
    assert!(vehicle.composes(&SettingsPart::AddLayout.tag()));

    vehicle.screen.press_key(ShellKey::Back);
    vehicle.settle()?;

    assert!(!vehicle.composes(&SettingsPart::Tab(SettingsTab::Keyboard).tag()));
    Ok(())
}

#[test]
fn the_home_tab_removes_and_adds_again_an_app_that_can_be_home() -> TestResult {
    let mut vehicle = vehicle_with_gallery_at_home()?;
    let gallery = HomeApp::Hosted(HostedApp::Activity(gallery()));
    open_tab(&mut vehicle, SettingsTab::Home)?;
    assert!(vehicle.composes(&SettingsPart::HomeApp(gallery.clone()).tag()));

    vehicle.tap(&SettingsPart::RemoveHomeApp(gallery.clone()).tag())?;
    assert!(
        vehicle
            .home_apps
            .with(|apps| apps.removed().contains(&gallery))
    );

    vehicle.tap(&SettingsPart::AddHomeApp(gallery.clone()).tag())?;
    assert!(
        vehicle
            .home_apps
            .with(|apps| apps.listed().contains(&gallery))
    );
    Ok(())
}

#[test]
fn the_home_tab_hides_the_home_app_behind_the_cards() -> TestResult {
    let mut vehicle = vehicle_with_gallery_at_home()?;
    open_tab(&mut vehicle, SettingsTab::Home)?;

    vehicle.tap(&SettingsPart::Switch(SwitchSetting::HomeAppShown).tag())?;

    assert!(vehicle.home_apps.with(HomeApps::is_hidden));
    Ok(())
}

#[test]
fn the_integrations_tab_shows_what_the_device_reports_and_passes_on_its_actions() -> TestResult {
    let mut vehicle = Vehicle::at_home()?;
    vehicle.integrations.set(IntegrationsStatus {
        media_access: Some(MediaAccess::NotGranted),
        vehicle_certificate: Some(VehicleCertificateState::Ready {
            updates_allowed: true,
        }),
    });
    open_tab(&mut vehicle, SettingsTab::Integrations)?;

    vehicle.tap(&SettingsPart::NotifyDevice.tag())?;
    vehicle.tap(&SettingsPart::CheckVehicleCertificate.tag())?;

    assert_eq!(
        *vehicle.integration_actions.borrow(),
        [
            IntegrationsAction::NotifyDeviceForMediaAccess,
            IntegrationsAction::CheckVehicleCertificate
        ]
    );
    vehicle.integrations.set(IntegrationsStatus {
        media_access: Some(MediaAccess::Granted),
        vehicle_certificate: Some(VehicleCertificateState::Needed),
    });
    vehicle.settle()?;
    assert!(!vehicle.composes(&SettingsPart::NotifyDevice.tag()));
    assert!(!vehicle.composes(&SettingsPart::CheckVehicleCertificate.tag()));
    assert!(vehicle.composes(&SettingsPart::SetUpOnDevice.tag()));
    Ok(())
}

#[test]
fn regular_activities_appear_on_the_home_tab_in_label_order_and_respect_app_access() -> TestResult {
    let zebra = ActivityName::new("org.example.zebra", "org.example.zebra.Main");
    let alpha = ActivityName::new("org.example.alpha", "org.example.alpha.Main");
    let hidden = ActivityName::new("org.example.hidden", "org.example.hidden.Main");
    let locked = ActivityName::new("org.example.locked", "org.example.locked.Main");
    let listed = Listed {
        apps: Vec::new(),
        activities: vec![
            LaunchableActivity {
                name: zebra.clone(),
                label: "Zebra".to_owned(),
                icon: None,
            },
            LaunchableActivity {
                name: alpha.clone(),
                label: "Alpha".to_owned(),
                icon: None,
            },
            LaunchableActivity {
                name: hidden.clone(),
                label: "Hidden".to_owned(),
                icon: None,
            },
            LaunchableActivity {
                name: locked.clone(),
                label: "Locked".to_owned(),
                icon: None,
            },
        ],
        cards_on_home: nothing_on_home(),
        home_apps: HomeApps::new(),
    };
    let mut vehicle = Vehicle::listing(WIDE, DisplaySettings::default(), listed)?;
    vehicle.screen.set_app_access(AppAccessPolicy::from_rules([
        (AppAccessKey::package(hidden.package()), AppAccess::Hidden),
        (AppAccessKey::package(locked.package()), AppAccess::Locked),
    ]));
    vehicle.settle()?;
    open_tab(&mut vehicle, SettingsTab::Home)?;

    let alpha_home = HomeApp::Hosted(HostedApp::Activity(alpha));
    let zebra_home = HomeApp::Hosted(HostedApp::Activity(zebra));
    let hidden_home = HomeApp::Hosted(HostedApp::Activity(hidden));
    let locked_home = HomeApp::Hosted(HostedApp::Activity(locked));

    let alpha_bounds = vehicle.bounds(&SettingsPart::AddHomeApp(alpha_home.clone()).tag())?;
    let zebra_bounds = vehicle.bounds(&SettingsPart::AddHomeApp(zebra_home).tag())?;
    assert!(alpha_bounds.y < zebra_bounds.y);
    assert!(!vehicle.composes(&SettingsPart::HomeApp(hidden_home).tag()));
    assert!(!vehicle.composes(&SettingsPart::HomeApp(locked_home).tag()));

    vehicle.tap(&SettingsPart::AddHomeApp(alpha_home.clone()).tag())?;
    assert_eq!(
        vehicle.home_apps.with(|apps| apps.listed().to_vec()),
        [alpha_home]
    );
    Ok(())
}

#[test]
fn settings_can_be_added_to_home_and_handles_back_from_its_subpage_on_home() -> TestResult {
    let mut vehicle = Vehicle::at_home()?;
    let settings_home = HomeApp::Included(IncludedAppKey::new("settings"));

    open_tab(&mut vehicle, SettingsTab::Home)?;
    assert!(vehicle.composes(&SettingsPart::AddHomeApp(settings_home.clone()).tag()));
    vehicle.tap(&SettingsPart::AddHomeApp(settings_home.clone()).tag())?;
    vehicle.settle()?;

    assert_eq!(
        vehicle.home_apps.with(|apps| apps.listed().to_vec()),
        std::slice::from_ref(&settings_home)
    );
    assert!(vehicle.composes(&SettingsPart::Tabs.tag()));
    assert!(vehicle.composes(&VehiclePart::Cards.tag()));
    assert!(!vehicle.composes(&TaskbarPart::Back.tag()));

    vehicle.tap(&SettingsPart::RemoveHomeApp(settings_home.clone()).tag())?;
    vehicle.settle()?;
    assert!(!vehicle.composes(&SettingsPart::Tabs.tag()));

    vehicle.open_launcher()?;
    vehicle.long_press(&vehicle.app_tag(SETTINGS)?)?;
    assert!(vehicle.composes(&menu_entry(MenuEntry::AddToHome)));
    vehicle.tap(&menu_entry(MenuEntry::AddToHome))?;
    vehicle.settle()?;
    vehicle.screen.press_key(ShellKey::Back);
    vehicle.settle()?;

    assert_eq!(
        vehicle.home_apps.with(|apps| apps.listed().to_vec()),
        [settings_home]
    );
    assert!(vehicle.composes(&SettingsPart::Tabs.tag()));
    assert!(vehicle.composes(&VehiclePart::Cards.tag()));
    assert!(!vehicle.composes(&TaskbarPart::Back.tag()));

    vehicle.tap(&SettingsPart::Tab(SettingsTab::Keyboard).tag())?;
    vehicle.tap(&SettingsPart::AddLayout.tag())?;
    assert!(vehicle.composes(&SettingsPart::Back.tag()));
    assert!(vehicle.composes(&TaskbarPart::Back.tag()));

    vehicle.screen.press_key(ShellKey::Back);
    vehicle.settle()?;
    assert!(!vehicle.composes(&SettingsPart::Back.tag()));
    assert!(vehicle.composes(&SettingsPart::AddLayout.tag()));
    assert!(vehicle.composes(&VehiclePart::Cards.tag()));
    assert!(!vehicle.composes(&TaskbarPart::Back.tag()));
    Ok(())
}

#[test]
fn a_pressed_card_keeps_back_off_the_home_settings_subpage() -> TestResult {
    let mut vehicle = Vehicle::at_home()?;
    let settings_home = HomeApp::Included(IncludedAppKey::new("settings"));
    vehicle.home_apps.change(HomeAppsChange::Add(settings_home));
    vehicle.settle()?;

    vehicle.tap(&SettingsPart::Tab(SettingsTab::Keyboard).tag())?;
    vehicle.tap(&SettingsPart::AddLayout.tag())?;
    assert!(vehicle.composes(&SettingsPart::Back.tag()));
    assert!(vehicle.composes(&TaskbarPart::Back.tag()));

    (vehicle.screen.presser())(&ShellWindow::Card(card()))?;
    vehicle.settle()?;
    assert!(!vehicle.composes(&TaskbarPart::Back.tag()));

    vehicle.screen.press_key(ShellKey::Back);
    vehicle.settle()?;
    assert!(vehicle.composes(&SettingsPart::Back.tag()));
    assert_eq!(vehicle.backs.take(), Vec::new());
    Ok(())
}
