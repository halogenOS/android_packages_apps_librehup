// SPDX-License-Identifier: GPL-3.0-only
use std::rc::Rc;
use std::time::Duration;

use lavashell_components::UiExt;
use lavashell_core::prelude::{
    Align, ColorScheme, Density, Dp, Modifier, MotionPreference, Rect, Ui, Viewport,
};
use librehup_language::Language;
use librehup_screens_test_support::Wallpaper;
use librehup_screens_theme::{PartThemes, VehicleTheme};
use librehup_screens_vehicle_home::{
    CardContent, CardContents, CardPlace, HomeRoom, SMALLEST_CARD, ShownContent,
    compose_card_frames, frame_cards,
};
use librehup_shell_model::{CardId, CardName, ProviderId, Shell};
use librehup_vehicle_apps::{CardSettings, CardView, DriverSide, MeasurementSystem, VehicleApp};
use librehup_vehicle_data::{Gear, ParkingBrakeState, SensorValues, Speed};

use super::{
    DRIVER_SIDES, Shown, TestError, TestResult, Values, WIDE, cruising, driving, fed_app,
    framed_screen, fuel_only, inside, right, with,
};
use crate::part::Part;

const CARD_PARTS: [Part; 5] = [
    Part::SpeedDial,
    Part::GearDisc,
    Part::CardCruise,
    Part::CardFuel,
    Part::Empty,
];

const CARD: &str = "card";

impl Shown {
    pub(super) fn card(values: Values, driver_side: DriverSide) -> Result<(Self, Rect), TestError> {
        let (VehicleApp { card, .. }, vehicle_data) = fed_app(Language::En)?;
        let view = card.ok_or(TestError::NoCard)?.view;
        let settings = CardSettings {
            driver_side,
            units: MeasurementSystem::Metric,
        };
        let composed = Rc::clone(&view);
        let viewport = Viewport::new(WIDE, Density::ONE);
        let screen = framed_screen(viewport, MotionPreference::Reduced, move |ui, theme| {
            ui.stack(Modifier::new().tag(CARD), |ui| {
                composed.compose(ui, theme, &settings);
            });
        })?;
        let mut shown = Self {
            screen,
            vehicle_data,
            follow_sources: Rc::new(move || view.follow_sources()),
            card_switch: None,
            page: None,
        };
        shown.publish(values)?;
        let card = shown.screen.bounds(&CARD)?;
        Ok((shown, card))
    }
}

pub(super) fn parked() -> Result<Values, TestError> {
    Ok(with(
        driving(0.0, Gear::Park, (Some(0.0), 214.0, 612.0))?,
        [SensorValues::ParkingBrake(ParkingBrakeState::Engaged)],
    ))
}

fn speed_only() -> Result<Values, TestError> {
    Ok(vec![SensorValues::Speed {
        speed: Speed::new(110.0)?,
        cruise_control: None,
    }])
}

fn without_speed() -> Result<Values, TestError> {
    let values = cruising()?.into_iter();
    Ok(values
        .filter(|value| !matches!(value, SensorValues::Speed { .. }))
        .collect())
}

#[test]
fn every_part_of_the_card_lies_inside_the_card() -> TestResult {
    let states = [cruising, parked, speed_only, without_speed, fuel_only];
    for side in DRIVER_SIDES {
        for values in states.iter().map(|state| state()).chain([Ok(Vec::new())]) {
            let (card, frame) = Shown::card(values?, side)?;
            let shown: Vec<Part> = (CARD_PARTS.into_iter())
                .filter(|&part| card.shows(part))
                .collect();
            assert_ne!(shown, []);
            for part in shown {
                assert!(inside(card.bounds(part)?, frame), "{part:?}");
            }
        }
    }
    Ok(())
}

#[test]
fn the_speed_dial_lies_on_the_driver_side_of_the_details() -> TestResult {
    for side in DRIVER_SIDES {
        let (card, _) = Shown::card(cruising()?, side)?;
        let dial = card.bounds(Part::SpeedDial)?;
        for part in [Part::GearDisc, Part::CardCruise, Part::CardFuel] {
            let detail = card.bounds(part)?;
            match side {
                DriverSide::Left => assert!(right(dial) <= detail.x, "{part:?}"),
                DriverSide::Right => assert!(right(detail) <= dial.x, "{part:?}"),
            }
        }
    }
    Ok(())
}

#[test]
fn a_lone_speed_dial_lies_in_the_middle_of_the_card() -> TestResult {
    let (card, frame) = Shown::card(speed_only()?, DriverSide::Left)?;
    let dial = card.bounds(Part::SpeedDial)?;
    let pixel = Viewport::new(frame.size(), Density::ONE).pixel();
    assert!((dial.center().x - frame.center().x).abs() < pixel);
    assert!(!card.shows(Part::GearDisc) && !card.shows(Part::CardCruise));
    Ok(())
}

#[test]
fn the_card_leaves_out_the_parts_whose_values_the_vehicle_does_not_send() -> TestResult {
    let (parked, _) = Shown::card(parked()?, DriverSide::Left)?;
    assert!(parked.shows(Part::SpeedDial) && parked.shows(Part::GearDisc));
    assert!(!parked.shows(Part::CardCruise) && !parked.shows(Part::CardFuel));
    let (without_speed, _) = Shown::card(without_speed()?, DriverSide::Left)?;
    assert!(!without_speed.shows(Part::SpeedDial) && !without_speed.shows(Part::CardCruise));
    assert!(without_speed.shows(Part::GearDisc) && without_speed.shows(Part::CardFuel));
    Ok(())
}

#[test]
fn the_card_shows_the_empty_state_while_the_vehicle_sent_nothing_that_a_part_shows() -> TestResult {
    let (card, _) = Shown::card(Vec::new(), DriverSide::Left)?;
    let parts = [
        Part::SpeedDial,
        Part::GearDisc,
        Part::CardCruise,
        Part::CardFuel,
    ];
    card.check_empty_state()?;
    assert!(parts.into_iter().all(|part| !card.shows(part)));
    Ok(())
}

struct OnHome {
    view: Rc<dyn CardView>,
    settings: CardSettings,
}

impl CardContent for OnHome {
    fn compose(&self, ui: &mut Ui, theme: &VehicleTheme) {
        self.view.compose(ui, theme, &self.settings);
    }

    fn preferred_width(&self) -> Option<Dp> {
        self.view.preferred_width()
    }
}

#[test]
fn the_empty_card_on_home_is_as_tall_as_the_smallest_card() -> TestResult {
    let (VehicleApp { card, .. }, _vehicle_data_stays_connected) = fed_app(Language::En)?;
    let card = card.ok_or(TestError::NoCard)?;
    let mut shell = Shell::new();
    shell.register_card(card.id.clone(), 0, true)?;
    let settings = CardSettings {
        driver_side: DriverSide::Left,
        units: MeasurementSystem::Metric,
    };
    let content: Rc<dyn CardContent> = Rc::new(OnHome {
        view: card.view,
        settings,
    });
    let contents =
        CardContents::from_iter([(card.id.clone(), ShownContent::AsLargeAsContent(content))]);
    let viewport = Viewport::new(WIDE, Density::ONE);
    let room = HomeRoom {
        size: WIDE,
        density: Density::ONE,
    };
    let themes = PartThemes::new(&Wallpaper::default().palettes(), ColorScheme::Dark);
    let screen = framed_screen(viewport, MotionPreference::Reduced, move |ui, _| {
        let frames = frame_cards(&shell, &contents, room, &themes.vehicle.spacing);
        compose_card_frames(ui, &themes, &frames, CardPlace::WholeRoom, Align::Start);
    })?;

    let frame = screen.bounds(&card.id.to_string())?;
    assert_eq!(frame.height, SMALLEST_CARD.height);
    Ok(())
}

struct WideCard(Dp);

impl CardContent for WideCard {
    fn compose(&self, ui: &mut Ui, _: &VehicleTheme) {
        ui.spacer(self.0, Dp::new(120.0), Modifier::new());
    }
}

#[test]
fn vitals_card_expands_its_layout_to_match_a_wider_vertical_card_on_home() -> TestResult {
    let (VehicleApp { card, .. }, vehicle_data) = fed_app(Language::En)?;
    let card = card.ok_or(TestError::NoCard)?;
    let wider_id = CardId::new(ProviderId::new("org.example.nav"), CardName::new("turn"));
    let mut shell = Shell::new();
    shell.register_card(card.id.clone(), 0, true)?;
    shell.register_card(wider_id.clone(), 1, true)?;
    let settings = CardSettings {
        driver_side: DriverSide::Left,
        units: MeasurementSystem::Metric,
    };
    let follow = Rc::clone(&card.view);
    let vitals_content: Rc<dyn CardContent> = Rc::new(OnHome {
        view: card.view,
        settings,
    });
    let wide_content: Rc<dyn CardContent> = Rc::new(WideCard(Dp::new(320.0)));
    let contents = CardContents::from_iter([
        (
            card.id.clone(),
            ShownContent::AsLargeAsContent(vitals_content),
        ),
        (
            wider_id.clone(),
            ShownContent::AsLargeAsContent(wide_content),
        ),
    ]);
    let viewport = Viewport::new(WIDE, Density::ONE);
    let room = HomeRoom {
        size: WIDE,
        density: Density::ONE,
    };
    let themes = PartThemes::new(&Wallpaper::default().palettes(), ColorScheme::Dark);
    let screen = framed_screen(viewport, MotionPreference::Reduced, move |ui, _| {
        let frames = frame_cards(&shell, &contents, room, &themes.vehicle.spacing);
        compose_card_frames(ui, &themes, &frames, CardPlace::WholeRoom, Align::Start);
    })?;
    let mut shown = Shown {
        screen,
        vehicle_data,
        follow_sources: Rc::new(move || follow.follow_sources()),
        card_switch: None,
        page: None,
    };
    shown.publish(cruising()?)?;

    let vitals_frame = shown.screen.bounds(&card.id.to_string())?;
    let wider_frame = shown.screen.bounds(&wider_id.to_string())?;
    assert_eq!(vitals_frame.width, Dp::new(320.0));
    assert_eq!(wider_frame.width, Dp::new(320.0));
    for part in [
        Part::SpeedDial,
        Part::GearDisc,
        Part::CardCruise,
        Part::CardFuel,
    ] {
        assert!(inside(shown.bounds(part)?, vitals_frame), "{part:?}");
    }
    let dial = shown.bounds(Part::SpeedDial)?;
    let gear = shown.bounds(Part::GearDisc)?;
    assert!(
        right(dial) < gear.x,
        "details {gear:?} should sit to the right of dial {dial:?} inside expanded {vitals_frame:?}"
    );
    Ok(())
}

#[test]
fn the_card_names_its_parts_with_what_they_show() -> TestResult {
    let (card, _) = Shown::card(cruising()?, DriverSide::Left)?;
    for (part, shows) in [
        (Part::SpeedDial, "110"),
        (Part::CardCruise, "110"),
        (Part::CardFuel, "61"),
        (Part::CardFuel, "402"),
    ] {
        let name = card.name_of(part)?;
        assert!(name.is_some_and(|name| name.contains(shows)), "{part:?}");
    }
    let (card, _) = Shown::card(parked()?, DriverSide::Left)?;
    let page = Shown::new(parked()?, WIDE, DriverSide::Left)?;
    let named = card.name_of(Part::GearDisc)?;
    assert!(named.is_some());
    assert_eq!(named, page.name_of(Part::GearDisc)?);
    Ok(())
}

#[test]
fn the_card_switch_lies_in_the_passenger_side_corner_across_from_the_view_switch() -> TestResult {
    for side in DRIVER_SIDES {
        let page = Shown::new(cruising()?, WIDE, side)?;
        let (view, card) = (
            page.bounds(Part::ViewSwitch)?,
            page.bounds(Part::CardSwitch)?,
        );
        assert_eq!(view.y, card.y);
        match side {
            DriverSide::Left => assert!(right(view) < card.x),
            DriverSide::Right => assert!(right(card) < view.x),
        }
    }
    Ok(())
}

#[test]
fn the_card_switch_puts_the_card_on_home_and_takes_it_off() -> TestResult {
    let mut page = Shown::new(cruising()?, WIDE, DriverSide::Left)?;
    let switch = page.card_switch.clone().ok_or(TestError::NoCard)?;
    assert!(!switch.is_on_home());
    for on_home in [true, false] {
        page.screen.tap(&Part::CardSwitch.tag())?;
        page.screen.settle(Duration::ZERO)?;
        assert_eq!(switch.is_on_home(), on_home);
    }
    Ok(())
}
