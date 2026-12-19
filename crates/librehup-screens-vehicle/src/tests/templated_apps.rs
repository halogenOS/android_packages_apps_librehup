// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeSet;
use std::convert::Infallible;

use icu_locale_core::locale;
use lavashell_core::prelude::{Dp, State};
use librehup_language::Language;
use librehup_projection_api::ShellKey;
use librehup_screens_launcher::{LaunchableActivity, Part as LauncherPart};
use librehup_screens_taskbar::Part as TaskbarPart;
use librehup_screens_templated_apps::Part as TemplatedAppPart;
use librehup_screens_test_support::{encloses, icon_outlines};
use librehup_screens_vitals::vitals_app;
use librehup_settings_core::{
    CardsOnHome, DisplayChoice, DisplaySettings, DriverSide, TaskbarEdge,
};
use librehup_shell_model::{
    ActivityName, HomeApp, HomeApps, HomeAppsChange, HostedApp, RememberedHomeApps,
};
use librehup_templated_apps::{
    Action, ActionId, ActionStrip, Header, ItemList, ListContent, ListTemplate, Loadable, Row,
    RowId, Screen, ScreenId, SearchTemplate, SessionState, Step, Suggestion, SuggestionId,
    Template, TemplateKind, TemplatedApp, TemplatedAppApiLevel, TemplatedAppCatalog,
    TemplatedAppId, TemplatedAppInteraction, TemplatedAppKind, Toast, ToastLength, Trip,
};
use librehup_vehicle_apps::{CardsOnHomeChoice, UnitNames};
use librehup_vehicle_data::vehicle_data_flow;

use super::keyboard::{bottom_bar, side_bar};
use super::{Listed, TestError, TestResult, Vehicle, WIDE, hosted_change, nothing_on_home};
use crate::VehiclePart;

const PAGE_MARGIN: Dp = Dp::new(12.0);

const ROAD: &str = "Calle San Martín";

fn nav_app() -> TemplatedAppId {
    TemplatedAppId::new("org.example.nav", "org.example.nav.NavCarAppService")
}

fn parking() -> TemplatedAppId {
    TemplatedAppId::new("org.example.parking", "org.example.parking.CarAppService")
}

const FILTER: ActionId = ActionId::new(91);

fn parking_list(stack_depth: u8) -> Screen {
    let rows = (1..=2)
        .map(|id| Row::titled(RowId::new(id), format!("Parkhaus {id}")))
        .collect();
    Screen {
        id: ScreenId::new("places"),
        step: stack_depth,
        stack_depth,
        template: Template::List(ListTemplate {
            header: Header::titled("Parking nearby"),
            content: Loadable::Loaded(ListContent::Single(ItemList::of(rows))),
            action_strip: Some(ActionStrip {
                actions: vec![Action::titled(FILTER, "Filter")],
            }),
            floating_actions: Vec::new(),
        }),
    }
}

fn hosted(id: TemplatedAppId, label: &str, kind: TemplatedAppKind, screen: Screen) -> TemplatedApp {
    TemplatedApp {
        session: SessionState::Hosted {
            api_level: TemplatedAppApiLevel::new(7),
        },
        screen: Some(screen),
        ..TemplatedApp::binding(id, label, vec![kind])
    }
}

fn nav_showing(screen: Screen) -> TemplatedApp {
    hosted(nav_app(), "Navigator", TemplatedAppKind::Navigation, screen)
}

fn catalog_of(apps: Vec<TemplatedApp>) -> TemplatedAppCatalog {
    let mut catalog = TemplatedAppCatalog::new();
    for app in apps {
        catalog.add(app);
    }
    catalog
}

fn vehicle_with(apps: Vec<TemplatedApp>) -> Result<Vehicle, TestError> {
    let mut vehicle = Vehicle::at_home()?;
    vehicle.screen.set_templated_apps(catalog_of(apps));
    vehicle.settle()?;
    Ok(vehicle)
}

fn guiding(trip: Trip) -> TemplatedApp {
    TemplatedApp {
        trip: Some(trip),
        ..nav_showing(parking_list(1))
    }
}

impl Vehicle {
    fn templated_app_entry(&self, app: &TemplatedAppId) -> Result<String, TestError> {
        let place = self.screen.inputs.launchable_templated_apps.with(|apps| {
            (apps.iter())
                .find(|(_, listed)| listed.id == *app)
                .map(|(place, _)| place)
        });
        let place = place.ok_or_else(|| TestError::NotListed(app.to_string()))?;
        Ok(LauncherPart::TemplatedApp(place).tag())
    }

    fn launch_templated_app(&mut self, app: &TemplatedAppId) -> TestResult {
        self.open_launcher()?;
        let entry = self.templated_app_entry(app)?;
        self.tap(&entry)?;
        self.settle()
    }

    fn shows_templated_app(&self, kind: TemplateKind) -> bool {
        self.composes(&VehiclePart::TemplatedApp.tag())
            && self.composes(&TemplatedAppPart::Template(kind).tag())
    }

    fn sent_to_templated_apps(&self) -> Vec<(TemplatedAppId, TemplatedAppInteraction)> {
        self.interactions_sent.take()
    }

    fn shows_map_on_home(&self) -> bool {
        self.composes(&VehiclePart::TemplatedAppMap.tag())
            && self.composes(&TemplatedAppPart::MapSurface.tag())
    }
}

#[test]
fn the_launcher_lists_the_hosted_templated_apps_and_leaves_refused_ones_off() -> TestResult {
    let refused = TemplatedApp {
        session: SessionState::Refused,
        ..hosted(
            parking(),
            "Parking",
            TemplatedAppKind::Parking,
            parking_list(1),
        )
    };
    let mut vehicle = vehicle_with(vec![nav_showing(parking_list(1)), refused])?;
    vehicle.open_launcher()?;

    let entry = vehicle.templated_app_entry(&nav_app())?;
    let name = vehicle.accessible_name(&entry)?.unwrap_or_default();
    assert!(name.contains("Navigator"), "{name}");
    assert!(vehicle.composes(&entry));
    assert!(matches!(
        vehicle.templated_app_entry(&parking()),
        Err(TestError::NotListed(_))
    ));
    Ok(())
}

#[test]
fn a_templated_app_opens_full_screen_from_the_launcher_and_starts_a_new_task() -> TestResult {
    let mut vehicle = vehicle_with(vec![nav_showing(parking_list(1))])?;
    vehicle.launch_templated_app(&nav_app())?;

    assert_eq!(vehicle.tasks_started.take(), [nav_app()]);
    assert!(vehicle.shows_templated_app(TemplateKind::List));
    assert!(!vehicle.composes(&LauncherPart::Card.tag()));
    let frames = vehicle.hosted_frames()?;
    assert!(
        frames.is_empty(),
        "the vehicle screen draws the app itself and hosts no window of it: {frames:?}"
    );
    Ok(())
}

#[test]
fn launching_an_open_templated_app_shows_it_without_starting_another_task() -> TestResult {
    let mut vehicle = vehicle_with(vec![nav_showing(parking_list(1))])?;
    vehicle.launch_templated_app(&nav_app())?;
    assert_eq!(vehicle.tasks_started.take(), [nav_app()]);

    vehicle.tap(&TaskbarPart::Launcher.tag())?;
    vehicle.launch_templated_app(&nav_app())?;

    assert_eq!(vehicle.tasks_started.take(), []);
    assert!(vehicle.shows_templated_app(TemplateKind::List));
    Ok(())
}

#[test]
fn a_templated_app_that_asks_to_come_to_the_front_opens_without_a_new_task() -> TestResult {
    let mut vehicle = vehicle_with(vec![nav_showing(parking_list(1))])?;

    vehicle.screen.open_templated_app(nav_app());
    vehicle.settle()?;

    assert_eq!(vehicle.tasks_started.take(), []);
    assert!(vehicle.shows_templated_app(TemplateKind::List));
    Ok(())
}

#[test]
fn an_ended_templated_app_leaves_the_vehicle_screen() -> TestResult {
    let mut vehicle = vehicle_with(vec![nav_showing(parking_list(1))])?;
    vehicle.launch_templated_app(&nav_app())?;

    vehicle.screen.end_templated_app(nav_app())?;
    vehicle.settle()?;

    assert!(!vehicle.composes(&VehiclePart::TemplatedApp.tag()));
    Ok(())
}

#[test]
fn a_tap_in_a_templated_app_reaches_that_app() -> TestResult {
    let mut vehicle = vehicle_with(vec![nav_showing(parking_list(1))])?;
    vehicle.launch_templated_app(&nav_app())?;

    vehicle.tap(&TemplatedAppPart::Action(FILTER).tag())?;

    assert_eq!(
        vehicle.sent_to_templated_apps(),
        [(nav_app(), TemplatedAppInteraction::TapAction(FILTER))]
    );
    Ok(())
}

#[test]
fn back_takes_a_templated_app_to_its_earlier_screen_and_closes_it_on_its_first() -> TestResult {
    let mut vehicle = vehicle_with(vec![nav_showing(parking_list(2))])?;
    vehicle.launch_templated_app(&nav_app())?;

    vehicle.screen.press_key(ShellKey::Back);
    vehicle.settle()?;
    assert_eq!(
        vehicle.sent_to_templated_apps(),
        [(nav_app(), TemplatedAppInteraction::Back)]
    );
    assert!(vehicle.shows_templated_app(TemplateKind::List));

    vehicle
        .screen
        .set_templated_apps(catalog_of(vec![nav_showing(parking_list(1))]));
    vehicle.screen.press_key(ShellKey::Back);
    vehicle.settle()?;
    assert_eq!(vehicle.sent_to_templated_apps(), []);
    assert!(!vehicle.composes(&VehiclePart::TemplatedApp.tag()));
    assert_eq!(vehicle.backs.take(), []);
    Ok(())
}

#[test]
fn the_turn_card_on_home_shows_the_trip_of_the_guiding_app_and_opens_it() -> TestResult {
    let trip = Trip {
        current_road: Some(ROAD.to_owned()),
        ..Trip::default()
    };
    let mut vehicle = vehicle_with(vec![guiding(trip)])?;

    let card = TemplatedAppPart::TurnCard.tag();
    let name = vehicle.accessible_name(&card)?.unwrap_or_default();
    assert!(name.contains(ROAD), "{name}");

    vehicle.tap(&card)?;
    vehicle.settle()?;
    assert_eq!(vehicle.tasks_started.take(), [nav_app()]);
    assert!(vehicle.shows_templated_app(TemplateKind::List));
    Ok(())
}

#[test]
fn home_shows_the_turn_card_only_while_an_app_guides_a_trip() -> TestResult {
    let mut vehicle = vehicle_with(vec![nav_showing(parking_list(1))])?;
    assert!(!vehicle.composes(&TemplatedAppPart::TurnCard.tag()));

    vehicle
        .screen
        .set_templated_apps(catalog_of(vec![guiding(Trip::loading())]));
    vehicle.settle()?;
    assert!(vehicle.composes(&TemplatedAppPart::TurnCard.tag()));

    vehicle
        .screen
        .set_templated_apps(catalog_of(vec![nav_showing(parking_list(1))]));
    vehicle.settle()?;
    assert!(!vehicle.composes(&TemplatedAppPart::TurnCard.tag()));
    Ok(())
}

#[test]
fn a_tapped_suggestion_on_home_reaches_the_app_that_suggested_it() -> TestResult {
    let reserve = ActionId::new(7);
    let suggesting = TemplatedApp {
        suggestions: vec![Suggestion {
            id: SuggestionId::new("reserve"),
            title: "Reserve Parkhaus Zentrum".to_owned(),
            subtitle: None,
            icon: None,
            action: reserve,
        }],
        ..hosted(
            parking(),
            "Parking",
            TemplatedAppKind::Parking,
            parking_list(1),
        )
    };
    let mut vehicle = vehicle_with(vec![suggesting])?;

    vehicle.tap(&TemplatedAppPart::Suggestion(0).tag())?;

    assert_eq!(
        vehicle.sent_to_templated_apps(),
        [(parking(), TemplatedAppInteraction::TapAction(reserve))]
    );
    Ok(())
}

#[test]
fn a_hosted_navigation_app_chosen_as_home_shows_behind_the_cards() -> TestResult {
    let home = HostedApp::TemplatedApp(nav_app());
    let listed = Listed {
        apps: Vec::new(),
        activities: Vec::new(),
        cards_on_home: nothing_on_home(),
        home_apps: HomeApps::restored(RememberedHomeApps {
            listed: vec![HomeApp::Hosted(home.clone())],
            removed: Vec::new(),
            active: Some(HomeApp::Hosted(home)),
            hidden: false,
        }),
    };
    let mut vehicle = Vehicle::listing(WIDE, DisplaySettings::default(), listed)?;
    vehicle.settle()?;
    assert!(!vehicle.composes(&VehiclePart::TemplatedApp.tag()));

    vehicle
        .screen
        .set_templated_apps(catalog_of(vec![nav_showing(parking_list(1))]));
    vehicle.settle()?;

    assert!(vehicle.shows_map_on_home());
    assert!(!vehicle.shows_templated_app(TemplateKind::List));
    assert!(vehicle.composes(&VehiclePart::Cards.tag()));
    assert!(!vehicle.composes(&LauncherPart::Card.tag()));
    assert_eq!(
        vehicle.screen.shown_templated_apps().get(),
        BTreeSet::from([nav_app()])
    );
    Ok(())
}

fn nav_at_home(trip: Trip) -> Result<Vehicle, TestError> {
    let home = HostedApp::TemplatedApp(nav_app());
    let listed = Listed {
        apps: Vec::new(),
        activities: Vec::new(),
        cards_on_home: nothing_on_home(),
        home_apps: HomeApps::restored(RememberedHomeApps {
            listed: vec![HomeApp::Hosted(home.clone())],
            removed: Vec::new(),
            active: Some(HomeApp::Hosted(home)),
            hidden: false,
        }),
    };
    let mut vehicle = Vehicle::listing(WIDE, DisplaySettings::default(), listed)?;
    vehicle
        .screen
        .set_templated_apps(catalog_of(vec![guiding(trip)]));
    vehicle.settle()?;
    Ok(vehicle)
}

#[test]
fn the_launcher_opens_the_screen_of_the_app_on_home_over_its_map() -> TestResult {
    let mut vehicle = nav_at_home(Trip::loading())?;
    assert!(vehicle.shows_map_on_home() && !vehicle.shows_templated_app(TemplateKind::List));

    vehicle.launch_templated_app(&nav_app())?;

    assert!(vehicle.shows_templated_app(TemplateKind::List));
    assert_eq!(vehicle.tasks_started.take(), []);
    Ok(())
}

#[test]
fn the_turn_card_opens_the_screen_of_the_app_on_home_over_its_map() -> TestResult {
    let trip = Trip {
        current_road: Some(ROAD.to_owned()),
        ..Trip::default()
    };
    let mut vehicle = nav_at_home(trip)?;

    vehicle.tap(&TemplatedAppPart::TurnCard.tag())?;
    vehicle.settle()?;

    assert!(vehicle.shows_templated_app(TemplateKind::List));
    assert_eq!(vehicle.tasks_started.take(), []);
    Ok(())
}

#[test]
fn the_app_that_asks_to_come_to_the_front_opens_over_its_map_on_home() -> TestResult {
    let mut vehicle = nav_at_home(Trip::loading())?;

    vehicle.screen.open_templated_app(nav_app());
    vehicle.settle()?;

    assert!(vehicle.shows_templated_app(TemplateKind::List));
    Ok(())
}

#[test]
fn the_controls_of_a_templated_app_full_screen_keep_clear_of_the_taskbar_on_every_edge()
-> TestResult {
    for edge in [TaskbarEdge::Bottom, TaskbarEdge::Side] {
        let settings = DisplaySettings::default().with(DisplayChoice::TaskbarEdge(edge));
        let mut vehicle = Vehicle::new(WIDE, settings)?;
        vehicle
            .screen
            .set_templated_apps(catalog_of(vec![nav_showing(parking_list(1))]));
        vehicle.settle()?;
        vehicle.launch_templated_app(&nav_app())?;

        let taskbar = vehicle.bounds(&VehiclePart::Taskbar.tag())?;
        for part in [
            TemplatedAppPart::Header,
            TemplatedAppPart::Action(FILTER),
            TemplatedAppPart::Row(RowId::new(1)),
            TemplatedAppPart::Row(RowId::new(2)),
        ] {
            let control = vehicle.bounds(&part.tag())?;
            let overlap = (control.intersection(taskbar))
                .map_or(0.0, |shared| shared.width.get().min(shared.height.get()));
            assert!(overlap < 0.01, "{edge:?} {part:?}: {control:?} {taskbar:?}");
        }
    }
    Ok(())
}

#[test]
fn the_shown_templated_apps_are_the_app_in_front_and_none_once_it_leaves() -> TestResult {
    let mut vehicle = vehicle_with(vec![
        nav_showing(parking_list(1)),
        hosted(
            parking(),
            "Parking",
            TemplatedAppKind::Parking,
            parking_list(1),
        ),
    ])?;
    assert_eq!(vehicle.screen.shown_templated_apps().get(), BTreeSet::new());

    vehicle.launch_templated_app(&parking())?;
    assert_eq!(
        vehicle.screen.shown_templated_apps().get(),
        BTreeSet::from([parking()])
    );

    vehicle.launch_templated_app(&nav_app())?;
    assert_eq!(
        vehicle.screen.shown_templated_apps().get(),
        BTreeSet::from([nav_app()])
    );

    vehicle.screen.end_templated_app(nav_app())?;
    vehicle.settle()?;
    assert_eq!(vehicle.screen.shown_templated_apps().get(), BTreeSet::new());

    vehicle.launch_templated_app(&parking())?;
    assert_eq!(
        vehicle.screen.shown_templated_apps().get(),
        BTreeSet::from([parking()])
    );
    Ok(())
}

#[test]
fn a_navigation_app_that_is_not_chosen_as_home_stays_off_home() -> TestResult {
    let mut vehicle = vehicle_with(vec![nav_showing(parking_list(1))])?;

    assert!(!vehicle.composes(&VehiclePart::TemplatedApp.tag()));
    assert!(!vehicle.shows_map_on_home());
    assert_eq!(vehicle.screen.shown_templated_apps().get(), BTreeSet::new());
    assert!(vehicle.home_apps.with(|apps| apps.listed().is_empty()));
    assert!(vehicle.kept_home_apps.borrow().is_empty());
    let available: Vec<HomeApp> = vehicle
        .available_homes
        .with(|apps| apps.iter().map(|entry| entry.app.clone()).collect());
    assert_eq!(
        available,
        [HomeApp::Hosted(HostedApp::TemplatedApp(nav_app()))]
    );

    vehicle
        .home_apps
        .change(hosted_change(HomeAppsChange::Add(HostedApp::TemplatedApp(
            nav_app(),
        ))));
    vehicle.settle()?;
    assert!(vehicle.shows_map_on_home());
    assert_eq!(
        vehicle.screen.shown_templated_apps().get(),
        BTreeSet::from([nav_app()])
    );
    Ok(())
}

#[test]
fn the_search_field_of_a_templated_app_types_with_the_built_in_keyboard() -> TestResult {
    let search = Screen {
        id: ScreenId::new("search"),
        step: 1,
        stack_depth: 1,
        template: Template::Search(SearchTemplate {
            header_action: None,
            initial_text: String::new(),
            hint: Some("Search places".to_owned()),
            results: Loadable::Loaded(ItemList::of(Vec::new())),
            action_strip: None,
            shows_keyboard_first: false,
        }),
    };
    let mut vehicle = vehicle_with(vec![nav_showing(search)])?;
    vehicle.launch_templated_app(&nav_app())?;
    assert!(!vehicle.keyboard_shown());

    vehicle.tap(&TemplatedAppPart::SearchField.tag())?;
    vehicle.settle()?;
    assert!(vehicle.keyboard_shown());
    vehicle.press_keys(&["o", "k"])?;

    assert_eq!(
        vehicle.sent_to_templated_apps(),
        [
            (
                nav_app(),
                TemplatedAppInteraction::SearchTextChanged("o".to_owned())
            ),
            (
                nav_app(),
                TemplatedAppInteraction::SearchTextChanged("ok".to_owned())
            ),
        ]
    );
    Ok(())
}

#[test]
fn a_templated_app_insets_its_bottom_by_only_the_keyboard_on_bottom_bar_and_keeps_side_bar()
-> TestResult {
    let search = Screen {
        id: ScreenId::new("search"),
        step: 1,
        stack_depth: 1,
        template: Template::Search(SearchTemplate {
            header_action: None,
            initial_text: String::new(),
            hint: Some("Search places".to_owned()),
            results: Loadable::Loaded(ItemList::of(Vec::new())),
            action_strip: None,
            shows_keyboard_first: false,
        }),
    };
    let app = TemplatedApp {
        toast: Some(Toast {
            text: "Ready".to_owned(),
            length: ToastLength::Long,
        }),
        ..nav_showing(search)
    };
    let catalog = catalog_of(vec![app]);
    let content = WIDE.content()?;

    let mut vehicle = Vehicle::new(WIDE, bottom_bar())?;
    vehicle.screen.set_templated_apps(catalog.clone());
    vehicle.screen.open_templated_app(nav_app());
    vehicle.settle()?;

    let taskbar = vehicle.bounds(&VehiclePart::Taskbar.tag())?;
    let island = vehicle.bounds(&TaskbarPart::Island.tag())?;
    let resting_toast = vehicle.bounds(&TemplatedAppPart::Toast.tag())?;
    assert_eq!(
        resting_toast.y + resting_toast.height,
        taskbar.y - PAGE_MARGIN
    );

    vehicle.tap(&TemplatedAppPart::SearchField.tag())?;
    vehicle.settle()?;
    assert!(!vehicle.composes(&TaskbarPart::Island.tag()));
    let panel = vehicle.panel().ok_or(TestError::NoKeyboard)?;
    assert_eq!(panel.y + panel.height, content.y + content.height);
    let lifted_toast = vehicle.bounds(&TemplatedAppPart::Toast.tag())?;
    assert_eq!(lifted_toast.y + lifted_toast.height, panel.y - PAGE_MARGIN);

    vehicle.press_keys(&["Hide keyboard"])?;
    assert_eq!(vehicle.bounds(&TaskbarPart::Island.tag())?, island);
    assert_eq!(
        vehicle.bounds(&TemplatedAppPart::Toast.tag())?,
        resting_toast
    );

    for driver_side in [DriverSide::Left, DriverSide::Right] {
        let mut side = Vehicle::new(WIDE, side_bar(driver_side))?;
        side.screen.set_templated_apps(catalog.clone());
        side.screen.open_templated_app(nav_app());
        side.settle()?;

        let side_taskbar = side.bounds(&VehiclePart::Taskbar.tag())?;
        side.tap(&TemplatedAppPart::SearchField.tag())?;
        side.settle()?;
        assert_eq!(side.bounds(&VehiclePart::Taskbar.tag())?, side_taskbar);
        let side_panel = side.panel().ok_or(TestError::NoKeyboard)?;
        assert_eq!(side_panel.intersection(side_taskbar), None);
        assert_eq!(side_panel.y + side_panel.height, content.y + content.height);
        let side_toast = side.bounds(&TemplatedAppPart::Toast.tag())?;
        assert_eq!(side_toast.y + side_toast.height, side_panel.y - PAGE_MARGIN);
        let header = side.bounds(&TemplatedAppPart::Header.tag())?;
        assert_eq!(header.intersection(side_taskbar), None);
    }
    Ok(())
}

#[test]
fn a_pinned_templated_app_home_slot_shows_the_car_badge_while_a_regular_activity_slot_shows_none()
-> TestResult {
    let car = lavashell_lucide::CAR_FRONT.icon()?;
    let gallery = ActivityName::new("org.example.gallery", "org.example.gallery.Main");
    let templated_home = HomeApp::Hosted(HostedApp::TemplatedApp(nav_app()));
    let activity_home = HomeApp::Hosted(HostedApp::Activity(gallery.clone()));
    let listed = Listed {
        apps: Vec::new(),
        activities: vec![LaunchableActivity {
            name: gallery,
            label: "Gallery".to_owned(),
            icon: None,
        }],
        cards_on_home: nothing_on_home(),
        home_apps: HomeApps::restored(RememberedHomeApps {
            listed: vec![templated_home.clone(), activity_home],
            removed: Vec::new(),
            active: Some(templated_home),
            hidden: false,
        }),
    };
    let mut vehicle = Vehicle::listing(WIDE, bottom_bar(), listed)?;
    vehicle
        .screen
        .set_templated_apps(catalog_of(vec![nav_showing(parking_list(1))]));
    vehicle.settle()?;

    assert!(vehicle.composes(&TaskbarPart::HomeSlotBadge { place: 0 }.tag()));
    assert!(!vehicle.composes(&TaskbarPart::HomeSlotBadge { place: 1 }.tag()));
    let ring = vehicle.bounds(&TaskbarPart::HomeSlotRing { place: 0 }.tag())?;
    let badge = vehicle.bounds(&TaskbarPart::HomeSlotBadge { place: 0 }.tag())?;
    assert!(encloses(ring, badge), "{badge:?} outside {ring:?}");
    assert!(
        badge.center().x > ring.center().x && badge.center().y < ring.center().y,
        "badge {badge:?} not in upper-right quadrant of {ring:?}"
    );
    assert!(vehicle.shown.path_bounds_inside(badge).is_some());
    assert_eq!(vehicle.shown.drawn_icon_paths(car), icon_outlines(car));
    Ok(())
}

#[test]
fn a_turn_card_with_a_long_road_name_stays_at_card_width_alongside_vitals_on_whole_room()
-> TestResult {
    let (_publisher, subscriber) = vehicle_data_flow();
    let Ok(unit_names) = UnitNames::read(|unit| Ok::<_, Infallible>(format!("{unit:?}")));
    let vitals = vitals_app(subscriber, &locale!("en"), Language::En, unit_names)?;
    let Some(vitals_card_id) = vitals.card.as_ref().map(|card| card.id.clone()) else {
        panic!("vehicle vitals offers a card");
    };
    let on_home = CardsOnHomeChoice::new(
        State::new(CardsOnHome::default().toggled(&vitals_card_id)),
        |_| {},
    );
    let mut vehicle = Vehicle::with_apps(WIDE, DisplaySettings::default(), vec![vitals], on_home)?;
    let short_trip = Trip {
        current_step: Some(Step {
            road: Some("Main St".to_owned()),
            cue: None,
            maneuver: None,
            lanes: Vec::new(),
            lanes_image: None,
        }),
        ..Trip::default()
    };
    vehicle
        .screen
        .set_templated_apps(catalog_of(vec![guiding(short_trip)]));
    vehicle.settle()?;
    let short_turn_bounds = vehicle.bounds(&TemplatedAppPart::TurnCard.tag())?;
    let short_vitals_bounds = vehicle.bounds(&vitals_card_id.to_string())?;

    let long_road = "Bundesautobahn 99 Nordostumfahrung München — Richtung Flughafen Franz Josef Strauß / Salzburg / Passau Ausfahrt Nordkreuz";
    assert!(long_road.chars().count() >= 120);
    let long_trip = Trip {
        current_step: Some(Step {
            road: Some(long_road.to_owned()),
            cue: None,
            maneuver: None,
            lanes: Vec::new(),
            lanes_image: None,
        }),
        ..Trip::default()
    };
    vehicle
        .screen
        .set_templated_apps(catalog_of(vec![guiding(long_trip)]));
    vehicle.settle()?;

    let long_turn_bounds = vehicle.bounds(&TemplatedAppPart::TurnCard.tag())?;
    let long_vitals_bounds = vehicle.bounds(&vitals_card_id.to_string())?;
    let cards_room = vehicle.bounds(&VehiclePart::Cards.tag())?;
    assert_eq!(short_turn_bounds.width, long_turn_bounds.width);
    assert_eq!(long_turn_bounds.width, long_vitals_bounds.width);
    assert_eq!(short_vitals_bounds.width, long_vitals_bounds.width);
    assert!(
        long_turn_bounds.width < cards_room.width / 2.0,
        "turn card width {:?} should stay well below half of room width {:?}",
        long_turn_bounds.width,
        cards_room.width,
    );
    Ok(())
}
