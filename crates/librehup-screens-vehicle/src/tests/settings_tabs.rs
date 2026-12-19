// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_keyboard::ShippedLayouts;
use librehup_projection_api::ShellKey;
use librehup_screens_launcher::LaunchableActivity;
use librehup_screens_settings::{Part as SettingsPart, SettingsTab, SwitchSetting};
use librehup_settings_core::{
    DisplaySettings, IntegrationsAction, IntegrationsStatus, KeyboardLayout, MediaAccess,
    VehicleCertificateState,
};
use librehup_shell_model::{HomeApp, HomeApps, HomeAppsChange, HostedApp};

use super::hosted_activities::gallery;
use super::{Listed, TestError, TestResult, Vehicle, WIDE, hosted_change, nothing_on_home};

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
