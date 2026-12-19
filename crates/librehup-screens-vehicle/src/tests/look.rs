// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::convert::Infallible;

use icu_locale_core::locale;
use lavashell_core::prelude::{Color, State};
use lavashell_core::ui::ViewTag;
use librehup_language::Language;
use librehup_screens_taskbar::Part as TaskbarPart;
use librehup_screens_test_support::Wallpaper;
use librehup_screens_theme::VehicleLook;
use librehup_screens_vitals::vitals_app;
use librehup_settings_core::{AppearanceMode, CardsOnHome, DisplaySettings};
use librehup_shell_model::CardId;
use librehup_vehicle_apps::{CardsOnHomeChoice, UnitNames};
use librehup_vehicle_data::{Daylight, Gear, SensorValues, vehicle_data_flow};

use super::{TestError, TestResult, Vehicle, WIDE, look, nothing_on_home};
use crate::VehiclePart;

const ORANGE: Wallpaper = Wallpaper { hue: 60.0 };

fn at(vehicle: Daylight) -> VehicleLook {
    VehicleLook {
        vehicle: Some(vehicle),
        ..look()
    }
}

fn unit_names() -> UnitNames {
    match UnitNames::read(|unit| Ok::<_, Infallible>(format!("{unit:?}"))) {
        Ok(names) => names,
    }
}

fn vehicle_with_vitals_card_on_home() -> Result<(Vehicle, CardId), TestError> {
    let (_publisher, subscriber) = vehicle_data_flow();
    let vitals = vitals_app(subscriber, &locale!("en"), Language::En, unit_names())?;
    let Some(card) = vitals.card.as_ref().map(|card| card.id.clone()) else {
        panic!("Vehicle vitals offers a card");
    };
    let on_home = CardsOnHomeChoice::new(State::new(CardsOnHome::default().toggled(&card)), |_| {});
    let vehicle = Vehicle::with_apps(WIDE, DisplaySettings::default(), vec![vitals], on_home)?;
    Ok((vehicle, card))
}

impl Vehicle {
    fn show_look(&mut self, look: &VehicleLook) -> TestResult {
        self.screen.set_look(look.clone());
        self.settle()
    }

    fn paints_at_centre<T: ViewTag + Clone>(
        &self,
        tag: &T,
        color: Color,
    ) -> Result<bool, TestError> {
        let fills = self.shown.fills_at_centre_of(tag)?;
        Ok(fills.iter().any(|fill| fill.color == color))
    }
}

#[test]
fn the_page_turns_day_or_night_on_the_next_frame_of_the_same_screen() -> TestResult {
    let mut vehicle = Vehicle::at_home()?;
    vehicle.open_settings()?;
    let page = VehiclePart::Page.tag();
    let (day, night) = (at(Daylight::Day).theme(), at(Daylight::Night).theme());
    assert!(vehicle.paints_at_centre(&page, day.colors.surface)?);

    vehicle.show_look(&at(Daylight::Night))?;
    assert!(vehicle.paints_at_centre(&page, night.colors.surface)?);
    assert!(!vehicle.paints_at_centre(&page, day.colors.surface)?);
    assert_eq!(vehicle.screen.theme(), night);

    vehicle.show_look(&at(Daylight::Day))?;
    assert!(vehicle.paints_at_centre(&page, day.colors.surface)?);
    assert!(!vehicle.paints_at_centre(&page, night.colors.surface)?);
    assert_eq!(vehicle.screen.theme(), day);
    Ok(())
}

#[test]
fn the_dark_mode_of_the_device_turns_the_page_night_while_the_vehicle_sends_no_reading()
-> TestResult {
    let mut vehicle = Vehicle::at_home()?;
    vehicle.open_settings()?;
    let silent = VehicleLook {
        vehicle: None,
        device_dark: true,
        ..look()
    };

    vehicle.show_look(&silent)?;
    let night = at(Daylight::Night).theme();
    assert!(vehicle.paints_at_centre(&VehiclePart::Page.tag(), night.colors.surface)?);
    Ok(())
}

#[test]
fn a_chosen_appearance_overrides_the_vehicle_and_device_on_the_page() -> TestResult {
    let mut vehicle = Vehicle::at_home()?;
    vehicle.open_settings()?;
    let page = VehiclePart::Page.tag();
    let (day, night) = (at(Daylight::Day).theme(), at(Daylight::Night).theme());

    let forced_dark = VehicleLook {
        appearance: AppearanceMode::Dark,
        vehicle: Some(Daylight::Day),
        device_dark: false,
        ..look()
    };
    vehicle.show_look(&forced_dark)?;
    assert!(vehicle.paints_at_centre(&page, night.colors.surface)?);
    assert_eq!(vehicle.screen.theme(), night);

    let forced_light = VehicleLook {
        appearance: AppearanceMode::Light,
        vehicle: Some(Daylight::Night),
        device_dark: true,
        ..look()
    };
    vehicle.show_look(&forced_light)?;
    assert!(vehicle.paints_at_centre(&page, day.colors.surface)?);
    assert_eq!(vehicle.screen.theme(), day);
    Ok(())
}

#[test]
fn new_wallpaper_colours_recolour_the_page_on_the_next_frame() -> TestResult {
    let mut vehicle = Vehicle::at_home()?;
    vehicle.open_settings()?;
    let page = VehiclePart::Page.tag();
    let blue = at(Daylight::Night);
    let orange = VehicleLook {
        palettes: ORANGE.palettes(),
        ..blue.clone()
    };
    vehicle.show_look(&blue)?;
    assert!(vehicle.paints_at_centre(&page, blue.theme().colors.surface)?);

    vehicle.show_look(&orange)?;
    assert!(vehicle.paints_at_centre(&page, orange.theme().colors.surface)?);
    assert!(!vehicle.paints_at_centre(&page, blue.theme().colors.surface)?);
    Ok(())
}

#[test]
fn the_vitals_card_on_home_stays_night_while_the_screen_turns_day_or_night() -> TestResult {
    let (mut vehicle, card) = vehicle_with_vitals_card_on_home()?;
    let card = card.to_string();
    let (day, night) = (at(Daylight::Day).theme(), at(Daylight::Night).theme());

    for shown in [Daylight::Day, Daylight::Night, Daylight::Day] {
        vehicle.show_look(&at(shown))?;
        assert!(
            vehicle.paints_at_centre(&card, night.colors.surface)?,
            "{shown:?}"
        );
        assert!(
            !vehicle.paints_at_centre(&card, day.colors.surface)?,
            "{shown:?}"
        );
    }
    Ok(())
}

#[test]
fn the_vitals_card_on_home_takes_new_wallpaper_colours_in_its_night_look() -> TestResult {
    let (mut vehicle, card) = vehicle_with_vitals_card_on_home()?;
    let card = card.to_string();
    let orange = VehicleLook {
        palettes: ORANGE.palettes(),
        ..at(Daylight::Day)
    };

    vehicle.show_look(&orange)?;
    let orange_night = orange.themes().night;
    assert!(vehicle.paints_at_centre(&card, orange_night.colors.surface)?);
    Ok(())
}

#[test]
fn the_vitals_page_stays_night_in_its_cluster_view_and_follows_the_screen_while_empty() -> TestResult
{
    let (publisher, subscriber) = vehicle_data_flow();
    let vitals = vitals_app(subscriber, &locale!("en"), Language::En, unit_names())?;
    let name = vitals.name;
    let mut vehicle = Vehicle::with_apps(
        WIDE,
        DisplaySettings::default(),
        vec![vitals],
        nothing_on_home(),
    )?;
    vehicle.tap(&TaskbarPart::Launcher.tag())?;
    vehicle.tap(&vehicle.app_tag(name)?)?;
    let page = VehiclePart::Page.tag();
    let themes = at(Daylight::Day).themes();
    assert!(vehicle.paints_at_centre(&page, themes.vehicle.colors.surface)?);

    publisher.publish(SensorValues::NightMode(Daylight::Day));
    vehicle.screen.follow_sources();
    vehicle.shown.frame()?;
    assert!(vehicle.paints_at_centre(&page, themes.vehicle.colors.surface)?);
    assert!(!vehicle.paints_at_centre(&page, themes.night.colors.surface)?);

    publisher.publish(SensorValues::Gear(Gear::Neutral));
    vehicle.screen.follow_sources();
    vehicle.shown.frame()?;
    assert!(vehicle.paints_at_centre(&page, themes.night.colors.surface)?);
    assert!(!vehicle.paints_at_centre(&page, themes.vehicle.colors.surface)?);
    Ok(())
}
