// SPDX-License-Identifier: GPL-3.0-only
use std::cell::Cell;
use std::rc::Rc;

use lavashell_components::UiExt;
use lavashell_core::prelude::{Dp, Modifier, Size, State, Ui};
use librehup_screens_taskbar::Part as TaskbarPart;
use librehup_screens_theme::VehicleTheme;
use librehup_settings_core::{CardsOnHome, DisplaySettings};
use librehup_shell_model::{CardId, CardName, ProviderId};
use librehup_vehicle_apps::{
    AppCard, AppPage, CardSettings, CardSwitch, CardView, CardsOnHomeChoice, PageArea, VehicleApp,
};

use super::{TestError, TestResult, Vehicle, WIDE, card, nothing_on_home};
use crate::VehicleScreenError;

const WEATHER_CARD: &str = "weather-card";
const WEATHER_SWITCH: &str = "weather-switch";
const NEEDED: Size = Size::new(Dp::new(300.0), Dp::new(152.0));

fn weather() -> CardId {
    CardId::new(ProviderId::new("org.example.weather"), CardName::new("now"))
}

struct SwitchPage {
    card: Rc<WeatherCard>,
}

impl AppPage for SwitchPage {
    fn compose(&self, ui: &mut Ui, _: &VehicleTheme, _: &PageArea, card: Option<&CardSwitch>) {
        if let Some(card) = card.cloned() {
            let button = Modifier::new()
                .tag(WEATHER_SWITCH)
                .size(NEEDED.width, NEEDED.height);
            ui.button(button, move || card.toggle(), |_| {});
        }
    }

    fn follow_sources(&self) {
        self.card.page_follows.set(self.card.page_follows.get() + 1);
    }
}

struct WeatherCard {
    size: State<Size>,
    follows: Cell<u32>,
    page_follows: Cell<u32>,
}

impl CardView for WeatherCard {
    fn compose(&self, ui: &mut Ui, _: &VehicleTheme, _: &CardSettings) {
        let size = self.size.get();
        ui.spacer(size.width, size.height, Modifier::new().tag(WEATHER_CARD));
    }

    fn follow_sources(&self) {
        self.follows.set(self.follows.get() + 1);
    }
}

fn weather_app(name: &'static str, card: &Rc<WeatherCard>) -> Result<VehicleApp, TestError> {
    Ok(VehicleApp {
        name,
        icon: lavashell_lucide::GAUGE.icon()?,
        page: Box::new(SwitchPage {
            card: Rc::clone(card),
        }),
        card: Some(AppCard {
            id: weather(),
            view: Rc::<WeatherCard>::clone(card),
        }),
        home: None,
    })
}

fn stored_in(chosen: &State<CardsOnHome>) -> CardsOnHomeChoice {
    let stored = chosen.clone();
    CardsOnHomeChoice::new(chosen.clone(), move |card| {
        stored.set(stored.peek().toggled(card));
    })
}

fn vehicle_with_weather() -> Result<(Vehicle, State<CardsOnHome>, Rc<WeatherCard>), TestError> {
    let view = Rc::new(WeatherCard {
        size: State::new(NEEDED),
        follows: Cell::new(0),
        page_follows: Cell::new(0),
    });
    let chosen = State::new(CardsOnHome::default());
    let apps = vec![weather_app("Weather", &view)?];
    let vehicle = Vehicle::with_apps(WIDE, DisplaySettings::default(), apps, stored_in(&chosen))?;
    Ok((vehicle, chosen, view))
}

fn put_on_home(chosen: &State<CardsOnHome>) {
    chosen.set(chosen.peek().toggled(&weather()));
}

#[test]
fn the_card_of_an_app_shows_on_home_after_the_hosted_cards_while_it_is_put_there() -> TestResult {
    let (mut vehicle, chosen, _) = vehicle_with_weather()?;
    assert!(!vehicle.composes(&WEATHER_CARD));

    put_on_home(&chosen);
    vehicle.settle()?;
    let frames = vehicle.screen.card_frames();
    let listed: Vec<&CardId> = frames.iter().map(|(id, _)| id).collect();
    assert_eq!(listed, [&card(), &weather()]);
    let hosted = vehicle.bounds(&card().to_string())?;
    let weather_frame = vehicle.bounds(&weather().to_string())?;
    assert!(hosted.y + hosted.height < weather_frame.y);
    assert_eq!(weather_frame.size(), NEEDED);
    assert!(vehicle.composes(&WEATHER_CARD));

    put_on_home(&chosen);
    vehicle.settle()?;
    assert!(!vehicle.composes(&WEATHER_CARD));
    Ok(())
}

#[test]
fn the_page_of_an_app_toggles_the_card_of_that_app_through_its_switch() -> TestResult {
    let (mut vehicle, chosen, _) = vehicle_with_weather()?;
    vehicle.tap(&TaskbarPart::Launcher.tag())?;
    vehicle.tap(&vehicle.app_tag("Weather")?)?;

    vehicle.tap(&WEATHER_SWITCH)?;
    assert!(chosen.peek().shows(&weather()));
    vehicle.tap(&WEATHER_SWITCH)?;
    assert_eq!(chosen.peek(), CardsOnHome::default());
    Ok(())
}

#[test]
fn a_card_on_home_is_as_large_as_its_content_after_a_change() -> TestResult {
    let (mut vehicle, chosen, view) = vehicle_with_weather()?;
    put_on_home(&chosen);
    vehicle.settle()?;

    let smaller = Size::new(NEEDED.width, NEEDED.height - Dp::new(32.0));
    view.size.set(smaller);
    vehicle.settle()?;

    assert_eq!(vehicle.bounds(&weather().to_string())?.size(), smaller);
    Ok(())
}

#[test]
fn the_card_and_the_page_of_an_app_follow_their_sources_while_neither_is_shown() -> TestResult {
    let (mut vehicle, _chosen, view) = vehicle_with_weather()?;
    vehicle.screen.follow_sources();
    vehicle.tap(&TaskbarPart::Launcher.tag())?;
    vehicle.screen.follow_sources();

    assert_eq!((view.follows.get(), view.page_follows.get()), (2, 2));
    Ok(())
}

#[test]
fn two_apps_that_offer_a_card_with_the_same_id_do_not_build_a_screen() -> TestResult {
    let view = Rc::new(WeatherCard {
        size: State::new(NEEDED),
        follows: Cell::new(0),
        page_follows: Cell::new(0),
    });
    let apps = vec![
        weather_app("Weather", &view)?,
        weather_app("Forecast", &view)?,
    ];
    let built = Vehicle::with_apps(WIDE, DisplaySettings::default(), apps, nothing_on_home());
    assert!(matches!(
        built,
        Err(TestError::Screen(VehicleScreenError::RepeatedAppCard(_)))
    ));
    Ok(())
}
