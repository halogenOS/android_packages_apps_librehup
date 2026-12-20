// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::rc::Rc;

use lavashell_core::prelude::{Density, MOTION, MotionPreference, State, View, Viewport};
use librehup_screens_controls::Taps;
use librehup_screens_test_support::Screen;
use librehup_screens_vehicle_home::{CardContent, CardFrame};
use librehup_settings_core::HourCycle;
use librehup_templated_apps::{
    Suggestion, SuggestionId, TemplatedAppCatalog, TemplatedAppInteraction, TemplatedAppKind, Trip,
};

use super::fixtures::{ARRIVAL, action_id, hosted, nav_app, trip};
use super::{TestError, TestResult, VEHICLE, dark_theme, screens};
use crate::{Part, TemplateImages, TemplatedAppCardTap};

struct ShownCard {
    screen: Screen,
    sent: State<Vec<TemplatedAppCardTap>>,
}

impl ShownCard {
    fn new(card: impl CardContent + 'static) -> Result<Self, TestError> {
        let theme = dark_theme();
        let view = View::new(lavashell_test_fixtures::facts(), move |ui| {
            card.compose(ui, &theme);
        });
        view.provide(&MOTION, MotionPreference::Reduced);
        let mut screen = Screen::new(view, Viewport::new(VEHICLE, Density::ONE));
        screen.frame()?;
        Ok(Self {
            screen,
            sent: State::new(Vec::new()),
        })
    }

    fn texts(&self) -> Vec<String> {
        (self.screen.view().accessibility().nodes.values())
            .filter_map(|node| node.name.clone())
            .collect()
    }
}

fn recording() -> (Taps<TemplatedAppCardTap>, State<Vec<TemplatedAppCardTap>>) {
    let sent = State::new(Vec::new());
    let recorded = sent.clone();
    (
        Taps::new(move |tap| recorded.update(|sent| sent.push(tap))),
        sent,
    )
}

fn guiding(trip: Trip) -> TemplatedAppCatalog {
    let mut catalog = TemplatedAppCatalog::new();
    catalog.add(librehup_templated_apps::TemplatedApp {
        trip: Some(trip),
        ..hosted(nav_app(), "Navigator", vec![TemplatedAppKind::Navigation])
    });
    catalog
}

#[test]
fn the_turn_card_shows_the_next_turn_and_the_arrival_and_opens_the_app() -> TestResult {
    let (taps, sent) = recording();
    let card = screens()?.turn_card(
        &guiding(trip()),
        TemplateImages::default(),
        HourCycle::TwentyFourHour,
        taps,
    );
    let Some(card) = card else {
        panic!("a guided trip has no turn card");
    };
    let mut shown = ShownCard::new(card)?;
    shown.sent = sent;
    let texts = shown.texts();
    let Some(name) = texts.iter().find(|text| text.contains("350 m")) else {
        panic!("the turn card does not tell the distance: {texts:?}");
    };
    assert!(
        name.contains("Calle San Martín") && name.contains(ARRIVAL),
        "{name}"
    );
    assert!(shown.screen.bounds(&Part::Maneuver.tag()).is_ok());
    shown.screen.tap(&Part::TurnCard.tag())?;
    shown.screen.frame()?;
    assert_eq!(shown.sent.get(), [TemplatedAppCardTap::Open(nav_app())]);
    Ok(())
}

#[test]
fn no_turn_card_shows_while_no_app_guides_a_trip() -> TestResult {
    let (taps, _) = recording();
    let mut catalog = TemplatedAppCatalog::new();
    catalog.add(hosted(
        nav_app(),
        "Navigator",
        vec![TemplatedAppKind::Navigation],
    ));
    let card = screens()?.turn_card(
        &catalog,
        TemplateImages::default(),
        HourCycle::TwelveHour,
        taps,
    );
    assert!(card.is_none());
    Ok(())
}

#[test]
fn a_trip_that_still_loads_shows_that_on_its_card() -> TestResult {
    let (taps, _) = recording();
    let card = screens()?.turn_card(
        &guiding(Trip::loading()),
        TemplateImages::default(),
        HourCycle::TwelveHour,
        taps,
    );
    let Some(card) = card else {
        panic!("a loading trip has no turn card");
    };
    let shown = ShownCard::new(card)?;
    assert!(shown.screen.bounds(&Part::Loading.tag()).is_ok());
    Ok(())
}

#[test]
fn a_tap_on_a_suggestion_passes_its_action_to_its_app() -> TestResult {
    let (taps, sent) = recording();
    let mut catalog = TemplatedAppCatalog::new();
    catalog.add(librehup_templated_apps::TemplatedApp {
        suggestions: vec![Suggestion {
            id: SuggestionId::new("home"),
            title: "Home".to_owned(),
            subtitle: Some("12 min".to_owned()),
            icon: None,
            action: action_id(70),
        }],
        ..hosted(nav_app(), "Navigator", vec![TemplatedAppKind::Navigation])
    });
    let card = screens()?.suggestions_card(&catalog, |_| true, TemplateImages::default(), taps);
    let Some(card) = card else {
        panic!("a suggestion makes no card");
    };
    let mut shown = ShownCard::new(card)?;
    shown.sent = sent;
    assert!(shown.texts().iter().any(|text| text == "Suggestions"));
    shown.screen.tap(&Part::Suggestion(0).tag())?;
    shown.screen.frame()?;
    assert_eq!(
        shown.sent.get(),
        [TemplatedAppCardTap::Interact {
            app: nav_app(),
            interaction: TemplatedAppInteraction::TapAction(action_id(70)),
        }]
    );
    Ok(())
}

#[test]
fn no_suggestions_card_shows_without_suggestions() -> TestResult {
    let (taps, _) = recording();
    let mut catalog = TemplatedAppCatalog::new();
    catalog.add(hosted(
        nav_app(),
        "Navigator",
        vec![TemplatedAppKind::Navigation],
    ));
    assert!(
        screens()?
            .suggestions_card(&catalog, |_| true, TemplateImages::default(), taps)
            .is_none()
    );
    Ok(())
}

#[test]
fn a_suggestion_row_places_its_icon_and_text_side_by_side_without_overlap() -> TestResult {
    let (taps, _) = recording();
    let mut catalog = TemplatedAppCatalog::new();
    catalog.add(librehup_templated_apps::TemplatedApp {
        suggestions: vec![Suggestion {
            id: SuggestionId::new("home"),
            title: "Home".to_owned(),
            subtitle: Some("12 min".to_owned()),
            icon: None,
            action: action_id(70),
        }],
        ..hosted(nav_app(), "Navigator", vec![TemplatedAppKind::Navigation])
    });
    let card = screens()?.suggestions_card(&catalog, |_| true, TemplateImages::default(), taps);
    let Some(card) = card else {
        panic!("a suggestion makes no card");
    };
    let shown = ShownCard::new(card)?;
    let row = shown.screen.bounds(&Part::Suggestion(0).tag())?;
    let Some(icon) = shown.screen.path_bounds_inside(row) else {
        panic!("no icon paths drawn inside suggestion row {row:?}");
    };
    let Some(title) = shown.screen.text_bounds_inside("Home", row) else {
        panic!("no title text drawn inside suggestion row {row:?}");
    };
    assert!(
        icon.x + icon.width <= title.x,
        "suggestion icon {icon:?} overlaps title {title:?}"
    );
    Ok(())
}

#[test]
fn a_turn_card_without_a_current_step_stacks_road_and_arrival_without_overlap() -> TestResult {
    let (taps, _) = recording();
    let road_only = Trip {
        current_step: None,
        current_road: Some("Avenida Reforma".to_owned()),
        ..trip()
    };
    let card = screens()?.turn_card(
        &guiding(road_only),
        TemplateImages::default(),
        HourCycle::TwentyFourHour,
        taps,
    );
    let Some(card) = card else {
        panic!("a guided trip has no turn card");
    };
    let shown = ShownCard::new(card)?;
    let card_bounds = shown.screen.bounds(&Part::TurnCard.tag())?;
    let Some(road) = shown
        .screen
        .text_bounds_inside("Avenida Reforma", card_bounds)
    else {
        panic!("no road text drawn inside turn card {card_bounds:?}");
    };
    let arrival = shown
        .screen
        .texts_inside(card_bounds)
        .into_iter()
        .find_map(|(text, rect)| text.contains(ARRIVAL).then_some(rect));
    let Some(arrival) = arrival else {
        panic!("no arrival text drawn inside turn card {card_bounds:?}");
    };
    assert!(
        road.y + road.height <= arrival.y,
        "road {road:?} overlaps arrival {arrival:?}"
    );
    Ok(())
}

#[test]
fn turn_and_suggestions_cards_report_a_matching_preferred_width() -> TestResult {
    let (turn_taps, _) = recording();
    let Some(turn) = screens()?.turn_card(
        &guiding(trip()),
        TemplateImages::default(),
        HourCycle::TwentyFourHour,
        turn_taps,
    ) else {
        panic!("a guided trip has no turn card");
    };
    let (suggestion_taps, _) = recording();
    let mut catalog = TemplatedAppCatalog::new();
    catalog.add(librehup_templated_apps::TemplatedApp {
        suggestions: vec![Suggestion {
            id: SuggestionId::new("home"),
            title: "Home".to_owned(),
            subtitle: None,
            icon: None,
            action: action_id(70),
        }],
        ..hosted(nav_app(), "Navigator", vec![TemplatedAppKind::Navigation])
    });
    let Some(suggestions) = screens()?.suggestions_card(
        &catalog,
        |_| true,
        TemplateImages::default(),
        suggestion_taps,
    ) else {
        panic!("a suggestion makes no card");
    };
    let turn_width = CardFrame::AsLargeAsContent(Some(Rc::new(turn))).preferred_width();
    let suggestions_width =
        CardFrame::AsLargeAsContent(Some(Rc::new(suggestions))).preferred_width();
    assert!(turn_width.is_some());
    assert_eq!(turn_width, suggestions_width);
    Ok(())
}
