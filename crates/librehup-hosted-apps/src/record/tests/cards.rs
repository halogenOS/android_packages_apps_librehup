// SPDX-License-Identifier: GPL-3.0-only
use librehup_shell_model::{CardError, CardName};

use super::{Refused, Vehicle, attached, connected, hosted, music, radio};
use crate::{
    AppPart, BindingId, CardWindow, Change, HostingError, ListedService, PartDeclaration,
    RequestedSize, ServiceName, TrackOffer, WindowId,
};

const PLAYER_SIZE: [f32; 2] = [300.0, 120.0];

fn player_size() -> Option<RequestedSize> {
    let [width, height] = PLAYER_SIZE;
    RequestedSize::new(width, height).ok()
}

fn declaring_cards(name: ServiceName) -> ListedService<Refused> {
    ListedService {
        parts: PartDeclaration::Read([AppPart::Card].into_iter().collect()),
        ..hosted(name)
    }
}

fn listed(binding: i64, names: &[&str]) -> Change<Refused> {
    Change::Cards {
        binding: BindingId::new(binding),
        names: names.iter().copied().map(CardName::new).collect(),
    }
}

fn sized(binding: i64, window: WindowId, [width, height]: [f32; 2]) -> Change<Refused> {
    Change::CardSize {
        binding: BindingId::new(binding),
        window,
        width,
        height,
    }
}

fn cards(vehicle: &Vehicle, app: &ServiceName) -> Vec<(String, CardWindow)> {
    let listed = vehicle.apps.cards().find(|(name, _, _)| *name == app);
    let windows = listed.into_iter().flat_map(|(_, _, cards)| cards.iter());
    windows
        .map(|(name, window)| (name.as_str().to_owned(), *window))
        .collect()
}

fn window(vehicle: &Vehicle, app: &ServiceName, card: &str) -> CardWindow {
    let mut cards = cards(vehicle, app).into_iter();
    cards
        .find_map(|(name, window)| (name == card).then_some(window))
        .unwrap_or_else(|| panic!("{card} of {app} is missing its window"))
}

fn attached_app(app: ListedService<Refused>) -> Vehicle {
    let mut vehicle = Vehicle::connect();
    vehicle.apply(Change::Listed(vec![app]));
    vehicle.apply(connected(1));
    vehicle.apply(attached(1, TrackOffer::Offered));
    let _calls_checked_by_the_hosting_tests = vehicle.binder.take();
    vehicle
}

#[test]
fn a_name_listed_again_keeps_its_window_and_size_and_a_new_name_gets_a_new_window() {
    let mut vehicle = attached_app(declaring_cards(music()));
    vehicle.apply(listed(1, &["player", "queue"]));
    let [player, queue] = ["player", "queue"].map(|card| window(&vehicle, &music(), card));
    assert_ne!(player.window, queue.window);

    vehicle.apply(sized(1, queue.window, PLAYER_SIZE));
    vehicle.apply(listed(1, &["timer", "queue"]));

    let names: Vec<String> = cards(&vehicle, &music())
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert_eq!(names, ["timer", "queue"]);
    let sized_queue = CardWindow {
        window: queue.window,
        size: player_size(),
    };
    assert_eq!(window(&vehicle, &music(), "queue"), sized_queue);
    let timer = window(&vehicle, &music(), "timer");
    assert!(![player.window, queue.window].contains(&timer.window));
}

#[test]
fn a_size_for_the_window_of_no_card_changes_nothing() {
    let mut vehicle = attached_app(declaring_cards(music()));
    vehicle.apply(listed(1, &["player"]));
    let before = cards(&vehicle, &music());
    let player = window(&vehicle, &music(), "player");

    vehicle.apply(sized(1, player.window.next(), PLAYER_SIZE));

    assert_eq!(cards(&vehicle, &music()), before);
}

#[test]
fn a_size_that_is_not_finite_and_above_zero_is_refused_and_changes_nothing() {
    let mut vehicle = attached_app(declaring_cards(music()));
    vehicle.apply(listed(1, &["player"]));
    let before = cards(&vehicle, &music());
    let player = window(&vehicle, &music(), "player");

    for size in [
        [0.0, 120.0],
        [300.0, -1.0],
        [f32::NAN, 120.0],
        [300.0, f32::INFINITY],
    ] {
        let failures = vehicle.apps.apply(sized(1, player.window, size));

        assert!(matches!(
            failures.as_slice(),
            [HostingError::CardSize { app, .. }] if *app == music()
        ));
    }
    assert_eq!(cards(&vehicle, &music()), before);
}

#[test]
fn a_name_listed_twice_is_refused_and_changes_nothing() {
    let mut vehicle = attached_app(declaring_cards(music()));
    vehicle.apply(listed(1, &["player"]));
    let before = cards(&vehicle, &music());

    let failures = vehicle.apps.apply(listed(1, &["queue", "player", "queue"]));

    assert!(matches!(
        failures.as_slice(),
        [HostingError::Cards { app, error: CardError::RepeatedName(name) }]
            if *app == music() && name.as_str() == "queue"
    ));
    assert_eq!(cards(&vehicle, &music()), before);
}

#[test]
fn the_cards_of_an_app_that_does_not_declare_them_are_refused() {
    let mut vehicle = attached_app(hosted(radio()));

    let failures = vehicle.apps.apply(listed(1, &["station"]));

    assert!(matches!(
        failures.as_slice(),
        [HostingError::Undeclared { app, part: AppPart::Card }] if *app == radio()
    ));
    assert_eq!(cards(&vehicle, &radio()), []);
}

#[test]
fn an_app_that_does_not_declare_cards_may_list_none() {
    let mut vehicle = attached_app(hosted(radio()));

    let failures = vehicle.apps.apply(listed(1, &[]));

    assert!(failures.is_empty());
    assert_eq!(cards(&vehicle, &radio()), []);
}

#[test]
fn an_app_listed_again_without_declaring_cards_loses_its_cards() {
    let mut vehicle = attached_app(declaring_cards(music()));
    vehicle.apply(listed(1, &["player"]));

    vehicle.apply(Change::Listed(vec![hosted(music())]));

    assert_eq!(cards(&vehicle, &music()), []);
}

#[test]
fn an_unreadable_manifest_is_reported_and_declares_no_cards() {
    let mut vehicle = Vehicle::connect();
    let unreadable = ListedService {
        parts: PartDeclaration::Unreadable(Refused),
        ..hosted(music())
    };

    let failures = vehicle.apps.apply(Change::Listed(vec![unreadable]));
    vehicle.apply(connected(1));
    vehicle.apply(attached(1, TrackOffer::Offered));

    assert!(matches!(
        failures.as_slice(),
        [HostingError::Manifest { app, error: Refused }] if *app == music()
    ));
    assert!(matches!(
        vehicle.apps.apply(listed(1, &["player"])).as_slice(),
        [HostingError::Undeclared {
            part: AppPart::Card,
            ..
        }]
    ));
}

#[test]
fn a_restarted_app_drops_its_cards_and_their_sizes() {
    let mut vehicle = attached_app(declaring_cards(music()));
    vehicle.apply(listed(1, &["player"]));
    let player = window(&vehicle, &music(), "player");
    vehicle.apply(sized(1, player.window, PLAYER_SIZE));

    vehicle.apply(Change::Disconnected(BindingId::new(1)));
    assert_eq!(cards(&vehicle, &music()), []);
    vehicle.apply(connected(1));
    vehicle.apply(attached(1, TrackOffer::Offered));
    vehicle.apply(listed(1, &["player"]));

    let restarted = window(&vehicle, &music(), "player");
    assert_eq!(restarted.size, None);
    assert_ne!(restarted.window, player.window);
}

#[test]
fn cards_listed_while_librehup_attaches_are_kept_once_it_is_attached() {
    let mut vehicle = Vehicle::connect();
    vehicle.apply(Change::Listed(vec![declaring_cards(music())]));
    vehicle.apply(connected(1));

    vehicle.apply(listed(1, &["player"]));
    vehicle.apply(attached(1, TrackOffer::Offered));

    assert_eq!(window(&vehicle, &music(), "player").size, None);
}
