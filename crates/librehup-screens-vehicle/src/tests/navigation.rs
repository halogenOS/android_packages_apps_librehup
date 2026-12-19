// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeSet;

use lavashell_components::UiExt;
use lavashell_core::prelude::{Modifier, Ui};
use librehup_media_core::{
    Media, MediaAction, NowPlaying, PackageName, PlaybackState, SourceApp, TransportAction,
};
use librehup_projection_api::ShellKey;
use librehup_screens_launcher::Part as LauncherPart;
use librehup_screens_settings::Part as SettingsPart;
use librehup_screens_taskbar::{MediaApp, Part as TaskbarPart, ShownTrack};
use librehup_screens_theme::VehicleTheme;
use librehup_settings_core::DisplaySettings;
use librehup_vehicle_apps::{AppPage, CardSwitch, PageArea, VehicleApp};

use super::{SETTINGS, TestError, TestResult, Vehicle, WIDE, nothing_on_home};
use crate::VehiclePart;

fn shows_settings(vehicle: &Vehicle) -> bool {
    vehicle.composes(&SettingsPart::Tabs.tag()) && !vehicle.composes(&VehiclePart::Cards.tag())
}

fn shows_home(vehicle: &Vehicle) -> bool {
    vehicle.composes(&VehiclePart::Cards.tag())
        && !vehicle.composes(&LauncherPart::Card.tag())
        && !vehicle.composes(&SettingsPart::Tabs.tag())
}

fn shows_launcher(vehicle: &Vehicle) -> bool {
    vehicle.composes(&LauncherPart::Card.tag()) && !vehicle.composes(&VehiclePart::Cards.tag())
}

struct TaggedPage(&'static str);

impl AppPage for TaggedPage {
    fn compose(&self, ui: &mut Ui, _: &VehicleTheme, _: &PageArea, _: Option<&CardSwitch>) {
        ui.space(Modifier::new().tag(self.0));
    }
}

fn tagged_app(name: &'static str, tag: &'static str) -> Result<VehicleApp, TestError> {
    Ok(VehicleApp {
        name,
        icon: lavashell_lucide::GAUGE.icon()?,
        page: Box::new(TaggedPage(tag)),
        card: None,
        home: None,
    })
}

#[test]
fn the_app_grid_opens_the_launcher_whose_app_opens_its_page_until_back() -> TestResult {
    let mut vehicle = Vehicle::at_home()?;
    assert!(shows_home(&vehicle));
    assert!(!vehicle.composes(&TaskbarPart::Back.tag()));

    vehicle.tap(&TaskbarPart::Launcher.tag())?;
    assert!(shows_launcher(&vehicle));
    vehicle.tap(&vehicle.app_tag(SETTINGS)?)?;
    assert!(shows_settings(&vehicle));
    vehicle.tap(&TaskbarPart::Back.tag())?;
    assert!(shows_home(&vehicle));
    assert!(!vehicle.composes(&TaskbarPart::Back.tag()));
    Ok(())
}

#[test]
fn back_is_hidden_beside_the_launcher_which_its_button_or_the_back_key_closes() -> TestResult {
    let mut vehicle = Vehicle::at_home()?;
    vehicle.tap(&TaskbarPart::Launcher.tag())?;
    assert!(shows_launcher(&vehicle));
    assert!(!vehicle.composes(&TaskbarPart::Back.tag()));

    vehicle.tap(&TaskbarPart::Launcher.tag())?;
    assert!(shows_home(&vehicle));
    vehicle.open_settings()?;
    vehicle.open_launcher()?;
    vehicle.screen.press_key(ShellKey::Back);
    vehicle.settle()?;
    assert!(shows_home(&vehicle));
    vehicle.open_settings()?;
    assert!(shows_settings(&vehicle));
    Ok(())
}

#[test]
fn the_launcher_button_shows_the_launcher_from_home_and_home_from_the_launcher_or_an_app()
-> TestResult {
    let mut vehicle = Vehicle::at_home()?;

    vehicle.tap(&TaskbarPart::Launcher.tag())?;
    assert!(shows_launcher(&vehicle));
    vehicle.tap(&TaskbarPart::Launcher.tag())?;
    assert!(shows_home(&vehicle));
    vehicle.open_settings()?;
    assert!(vehicle.composes(&TaskbarPart::Back.tag()));
    vehicle.tap(&TaskbarPart::Launcher.tag())?;
    assert!(shows_home(&vehicle));
    assert!(!vehicle.composes(&TaskbarPart::Back.tag()));
    vehicle.tap(&TaskbarPart::Launcher.tag())?;
    assert!(shows_launcher(&vehicle));
    vehicle.tap(&LauncherPart::OpenApp { last_used: 0 }.tag())?;
    assert!(shows_settings(&vehicle));
    Ok(())
}

#[test]
fn the_launcher_lists_the_apps_by_name_and_each_opens_its_own_page() -> TestResult {
    let apps = vec![
        tagged_app("Weather", "weather-page")?,
        tagged_app("Agenda", "agenda-page")?,
    ];
    let mut vehicle =
        Vehicle::with_apps(WIDE, DisplaySettings::default(), apps, nothing_on_home())?;

    for (name, page) in [("Agenda", "agenda-page"), ("Weather", "weather-page")] {
        vehicle.tap(&TaskbarPart::Launcher.tag())?;
        vehicle.tap(&vehicle.app_tag(name)?)?;
        assert!(vehicle.composes(&page), "{page}");
        vehicle.tap(&TaskbarPart::Back.tag())?;
    }
    vehicle.tap(&TaskbarPart::Launcher.tag())?;
    vehicle.tap(&vehicle.app_tag(SETTINGS)?)?;
    assert!(shows_settings(&vehicle));
    Ok(())
}

#[test]
fn back_from_a_second_app_returns_to_home_while_keeping_the_first_app_open() -> TestResult {
    let apps = vec![
        tagged_app("Weather", "weather-page")?,
        tagged_app("Agenda", "agenda-page")?,
    ];
    let mut vehicle =
        Vehicle::with_apps(WIDE, DisplaySettings::default(), apps, nothing_on_home())?;

    vehicle.open_launcher()?;
    vehicle.tap(&vehicle.app_tag("Weather")?)?;
    assert!(vehicle.composes(&"weather-page"));

    vehicle.open_launcher()?;
    vehicle.tap(&vehicle.app_tag("Agenda")?)?;
    assert!(vehicle.composes(&"agenda-page"));

    vehicle.tap(&TaskbarPart::Back.tag())?;
    assert!(shows_home(&vehicle));
    assert!(!vehicle.composes(&"weather-page"));
    assert!(!vehicle.composes(&"agenda-page"));

    vehicle.open_launcher()?;
    vehicle.tap(&LauncherPart::OpenApp { last_used: 0 }.tag())?;
    assert!(vehicle.composes(&"weather-page"));
    Ok(())
}

pub(super) fn show_music(vehicle: &mut Vehicle, app: MediaApp) -> TestResult {
    let media = Media {
        title: Some("Track".to_owned()),
        artist: None,
        album: None,
        cover: None,
        progress: None,
    };
    let actions = BTreeSet::from([MediaAction::Pause]);
    let source = SourceApp {
        package: PackageName::new("org.example.music"),
        label: "Music".to_owned(),
        icon: None,
    };
    let playing = NowPlaying::Loaded {
        state: Some(PlaybackState::Playing),
        media: &media,
        actions: &actions,
        source: &source,
    };
    (vehicle.screen).set_now_playing(ShownTrack::of(playing, None, None, app));
    vehicle.settle()
}

#[test]
fn media_taps_are_handed_on_and_leave_the_page_as_it_is() -> TestResult {
    let mut vehicle = Vehicle::at_home()?;
    show_music(&mut vehicle, MediaApp::OpensFullScreen)?;

    vehicle.tap(&TaskbarPart::PlayPause.tag())?;
    assert_eq!(vehicle.transports.take(), [TransportAction::Pause]);
    assert!(shows_home(&vehicle));
    Ok(())
}

#[test]
fn a_tap_on_the_playing_app_opens_it_only_when_it_opens_full_screen() -> TestResult {
    let mut vehicle = Vehicle::at_home()?;
    show_music(&mut vehicle, MediaApp::StaysOnDevice)?;
    vehicle.tap(&TaskbarPart::MediaApp.tag())?;
    assert_eq!(vehicle.now_playing_opened.get(), 0);

    show_music(&mut vehicle, MediaApp::OpensFullScreen)?;
    vehicle.tap(&TaskbarPart::MediaApp.tag())?;
    assert_eq!(vehicle.now_playing_opened.get(), 1);
    assert_eq!(vehicle.transports.take(), []);
    Ok(())
}
