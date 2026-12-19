// SPDX-License-Identifier: GPL-3.0-only
use librehup_shell_model::{
    CardId, CardName, PageName, PageNumber, ProviderId, ShellWindow, WindowRequest,
};

use super::{Refused, Vehicle, attached, connected, hosted, music, radio};
use crate::{
    AppPart, BackTaken, BindingId, Change, HostingError, ListedService, OpenAppRefusal,
    PartDeclaration, ServiceName, TrackOffer, WindowId,
};

fn declaring(name: ServiceName, parts: &[AppPart]) -> ListedService<Refused> {
    ListedService {
        parts: PartDeclaration::Read(parts.iter().copied().collect()),
        ..hosted(name)
    }
}

fn attached_apps(apps: Vec<ListedService<Refused>>) -> Vehicle {
    let bindings: Vec<i64> = (1..).zip(&apps).map(|(binding, _)| binding).collect();
    let mut vehicle = Vehicle::connect();
    vehicle.apply(Change::Listed(apps));
    for binding in bindings {
        vehicle.apply(connected(binding));
        vehicle.apply(attached(binding, TrackOffer::NotOffered));
    }
    let _calls_checked_by_the_hosting_tests = vehicle.binder.take();
    vehicle
}

fn provider(app: &ServiceName) -> ProviderId {
    ProviderId::from(app)
}

fn page(app: &ServiceName, window: i32) -> ShellWindow<ProviderId> {
    ShellWindow::Page {
        app: provider(app),
        page: PageNumber::from(WindowId::new(window)),
    }
}

fn home_windows(vehicle: &Vehicle) -> Vec<(&ServiceName, Option<BindingId>)> {
    (vehicle.apps.homes())
        .map(|home| (home.app, home.shown.map(|window| window.binding)))
        .collect()
}

fn opened_page(request: &WindowRequest<ProviderId>) -> Option<PageNumber> {
    match request {
        WindowRequest::OpenApp {
            first_page: page, ..
        }
        | WindowRequest::OpenPage { page, .. } => Some(*page),
        _ => None,
    }
}

#[test]
fn every_listed_app_that_declares_home_offers_a_window_of_its_own() {
    let vehicle = attached_apps(vec![
        declaring(music(), &[AppPart::Card]),
        declaring(radio(), &[AppPart::Home, AppPart::Card]),
    ]);

    assert_eq!(
        home_windows(&vehicle),
        [(&radio(), Some(BindingId::new(2)))]
    );
}

#[test]
fn a_home_app_shows_its_window_once_it_is_attached_and_offers_home_meanwhile() {
    let mut vehicle = Vehicle::connect();
    vehicle.apply(Change::Listed(vec![
        declaring(music(), &[AppPart::Home]),
        declaring(radio(), &[AppPart::Home]),
    ]));
    vehicle.apply(connected(2));
    vehicle.apply(attached(2, TrackOffer::NotOffered));
    assert_eq!(
        home_windows(&vehicle),
        [(&music(), None), (&radio(), Some(BindingId::new(2)))]
    );

    vehicle.apply(connected(1));
    vehicle.apply(attached(1, TrackOffer::NotOffered));

    assert_eq!(
        home_windows(&vehicle),
        [
            (&music(), Some(BindingId::new(1))),
            (&radio(), Some(BindingId::new(2)))
        ]
    );
    assert_eq!(
        vehicle.apps.attached().collect::<Vec<_>>(),
        [(&music(), BindingId::new(1)), (&radio(), BindingId::new(2))]
    );
}

#[test]
fn an_app_that_stops_being_attached_ends_its_windows() {
    let mut vehicle = attached_apps(vec![
        declaring(music(), &[AppPart::App]),
        declaring(radio(), &[AppPart::App]),
    ]);

    vehicle.apply(Change::Disconnected(BindingId::new(1)));
    vehicle.apply(connected(1));
    vehicle.apply(attached(1, TrackOffer::NotOffered));
    vehicle.apply(Change::Died(BindingId::new(2)));

    assert_eq!(
        vehicle.apps.take_window_requests(),
        [
            WindowRequest::AppEnded(provider(&music())),
            WindowRequest::AppEnded(provider(&radio())),
        ]
    );
}

#[test]
fn an_app_opens_another_attached_app_that_declares_a_full_screen_window() {
    let mut vehicle = attached_apps(vec![
        declaring(music(), &[AppPart::Card]),
        declaring(radio(), &[AppPart::App]),
    ]);

    vehicle.apply(Change::OpenApp {
        binding: BindingId::new(1),
        app: radio().to_string(),
    });

    let requests = vehicle.apps.take_window_requests();
    assert!(matches!(
        requests.as_slice(),
        [WindowRequest::OpenApp { app, .. }] if *app == provider(&radio())
    ));
    assert_eq!(vehicle.apps.take_window_requests(), []);
}

#[test]
fn an_app_to_open_that_cannot_open_full_screen_is_refused() {
    let mut vehicle = attached_apps(vec![
        declaring(music(), &[AppPart::App]),
        declaring(radio(), &[AppPart::Card]),
    ]);
    let other = ServiceName::new("org.example.other", "org.example.other.Projected");
    let refused = [
        (
            "org.example.radio".to_owned(),
            OpenAppRefusal::NotAServiceName,
        ),
        (other.to_string(), OpenAppRefusal::NotListed),
        (radio().to_string(), OpenAppRefusal::NoAppWindow),
    ];

    for (target, refusal) in refused {
        let failures = vehicle.apps.apply(Change::OpenApp {
            binding: BindingId::new(1),
            app: target.clone(),
        });

        assert!(
            matches!(
                failures.as_slice(),
                [HostingError::OpenApp { app, target: named, refusal: given }]
                    if *app == music() && *named == target && *given == refusal
            ),
            "{target}"
        );
    }
    assert_eq!(vehicle.apps.take_window_requests(), []);
}

#[test]
fn an_app_to_open_that_is_not_attached_is_refused() {
    let mut vehicle = Vehicle::connect();
    vehicle.apply(Change::Listed(vec![
        declaring(music(), &[AppPart::App]),
        declaring(radio(), &[AppPart::App]),
    ]));
    vehicle.apply(connected(1));
    vehicle.apply(attached(1, TrackOffer::NotOffered));

    let failures = vehicle.apps.apply(Change::OpenApp {
        binding: BindingId::new(1),
        app: radio().to_string(),
    });

    assert!(matches!(
        failures.as_slice(),
        [HostingError::OpenApp {
            refusal: OpenAppRefusal::NotAttached,
            ..
        }]
    ));
}

#[test]
fn a_page_opens_over_the_window_it_is_asked_from_with_a_new_window() {
    let mut vehicle = attached_apps(vec![declaring(music(), &[AppPart::App])]);
    vehicle.apply(Change::OpenApp {
        binding: BindingId::new(1),
        app: music().to_string(),
    });
    let first = vehicle.apps.take_window_requests();
    let Some(list) = first.first().and_then(opened_page) else {
        panic!("no page opened: {first:?}");
    };
    let list = WindowId::of_page(list).unwrap_or_else(|error| panic!("{error}"));

    vehicle.apply(Change::OpenPage {
        binding: BindingId::new(1),
        window: list,
        page: "episode".to_owned(),
    });

    let requests = vehicle.apps.take_window_requests();
    let [WindowRequest::OpenPage { from, name, page }] = requests.as_slice() else {
        panic!("no page opened: {requests:?}");
    };
    assert_eq!(*from, page_of(list));
    assert_eq!(*name, PageName::new("episode"));
    assert_ne!(*page, PageNumber::from(list));
}

fn page_of(window: WindowId) -> ShellWindow<ProviderId> {
    ShellWindow::Page {
        app: provider(&music()),
        page: PageNumber::from(window),
    }
}

#[test]
fn a_page_of_an_app_that_declares_no_full_screen_window_is_refused() {
    let mut vehicle = attached_apps(vec![declaring(music(), &[AppPart::Card])]);

    let failures = vehicle.apps.apply(Change::OpenPage {
        binding: BindingId::new(1),
        window: WindowId::new(1),
        page: "episode".to_owned(),
    });

    assert!(matches!(
        failures.as_slice(),
        [HostingError::Undeclared { app, part: AppPart::App }] if *app == music()
    ));
    assert_eq!(vehicle.apps.take_window_requests(), []);
}

#[test]
fn a_card_window_opens_a_page_from_its_card() {
    let mut vehicle = attached_apps(vec![declaring(music(), &[AppPart::App, AppPart::Card])]);
    vehicle.apply(Change::Cards {
        binding: BindingId::new(1),
        names: vec![CardName::new("player")],
    });
    let player = vehicle.apps.cards().flat_map(|(_, _, cards)| cards.iter());
    let Some(window) = player.map(|(_, card)| card.window).next() else {
        panic!("the player card has no window");
    };

    vehicle.apply(Change::OpenPage {
        binding: BindingId::new(1),
        window,
        page: "queue".to_owned(),
    });

    let card = ShellWindow::Card(CardId::new(provider(&music()), CardName::new("player")));
    assert!(matches!(
        vehicle.apps.take_window_requests().as_slice(),
        [WindowRequest::OpenPage { from, .. }] if *from == card
    ));
}

#[test]
fn window_calls_name_the_home_window_the_card_or_the_page_they_are_made_for() {
    let mut vehicle = attached_apps(vec![declaring(music(), &[AppPart::Home, AppPart::App])]);
    let Some(home) = vehicle.apps.homes().find_map(|home| home.shown) else {
        panic!("music declares home");
    };
    let binding = BindingId::new(1);

    vehicle.apply(Change::HandlesBack {
        binding,
        window: home.window,
        handles: true,
    });
    vehicle.apply(Change::Passthrough {
        binding,
        window: WindowId::new(40),
        passthrough: true,
    });
    vehicle.apply(Change::RequestClose {
        binding,
        window: WindowId::new(40),
    });
    vehicle.apply(Change::ShowLauncher(binding));
    vehicle.apply(Change::BackAnswered {
        binding,
        window: WindowId::new(40),
        taken: BackTaken::Declined,
    });
    vehicle.apply(Change::BackAnswered {
        binding,
        window: WindowId::new(41),
        taken: BackTaken::ByApp,
    });

    assert_eq!(
        vehicle.apps.take_window_requests(),
        [
            WindowRequest::HandleBack {
                window: ShellWindow::Home(provider(&music())),
                handles: true,
            },
            WindowRequest::Passthrough {
                window: page(&music(), 40),
                passthrough: true,
            },
            WindowRequest::Close(page(&music(), 40)),
            WindowRequest::ShowLauncher,
            WindowRequest::BackDeclined(page(&music(), 40)),
        ]
    );
}

#[test]
fn window_calls_of_an_app_that_is_not_attached_are_dropped() {
    let mut vehicle = Vehicle::connect();
    vehicle.apply(Change::Listed(vec![declaring(music(), &[AppPart::App])]));

    vehicle.apply(Change::ShowLauncher(BindingId::new(1)));
    vehicle.apply(Change::RequestClose {
        binding: BindingId::new(1),
        window: WindowId::new(1),
    });

    assert_eq!(vehicle.apps.take_window_requests(), []);
}

#[test]
fn a_service_name_reads_as_package_and_whole_class() {
    assert_eq!(
        "org.example.music/org.example.music.Projected".parse(),
        Ok(music())
    );
    for text in [
        "org.example.music",
        "/Projected",
        "org.example.music/",
        "a/b/c",
    ] {
        assert!(text.parse::<ServiceName>().is_err(), "{text}");
    }
}

fn offering_tracks(apps: Vec<ListedService<Refused>>) -> Vehicle {
    let bindings: Vec<i64> = (1..).zip(&apps).map(|(binding, _)| binding).collect();
    let mut vehicle = Vehicle::connect();
    vehicle.apply(Change::Listed(apps));
    for binding in bindings {
        vehicle.apply(connected(binding));
        vehicle.apply(attached(binding, TrackOffer::Offered));
    }
    let _calls_checked_by_the_hosting_tests = vehicle.binder.take();
    vehicle
}

#[test]
fn opening_the_app_of_a_binding_asks_for_its_full_screen_window() {
    let mut vehicle = offering_tracks(vec![
        declaring(music(), &[AppPart::App]),
        declaring(radio(), &[AppPart::App]),
    ]);

    vehicle.apps.open_app_of(BindingId::new(2));

    let requests = vehicle.apps.take_window_requests();
    assert!(
        matches!(
            requests.as_slice(),
            [WindowRequest::OpenApp { app, .. }] if *app == provider(&radio())
        ),
        "{requests:?}"
    );
}

#[test]
fn each_opening_of_an_app_asks_for_a_window_of_its_own() {
    let mut vehicle = offering_tracks(vec![declaring(music(), &[AppPart::App])]);

    vehicle.apps.open_app_of(BindingId::new(1));
    vehicle.apps.open_app_of(BindingId::new(1));

    let pages: Vec<PageNumber> = (vehicle.apps.take_window_requests().iter())
        .filter_map(opened_page)
        .collect();
    assert_eq!(pages.len(), 2);
    assert_ne!(pages[0], pages[1]);
}

#[test]
fn opening_the_app_of_a_binding_that_is_not_attached_opens_nothing() {
    let mut vehicle = offering_tracks(vec![declaring(music(), &[AppPart::App])]);

    vehicle.apps.open_app_of(BindingId::new(5));

    assert_eq!(vehicle.apps.take_window_requests(), []);
}

#[test]
fn opening_an_app_without_a_full_screen_window_opens_nothing() {
    let mut vehicle = offering_tracks(vec![declaring(music(), &[AppPart::Card])]);

    vehicle.apps.open_app_of(BindingId::new(1));

    assert_eq!(vehicle.apps.take_window_requests(), []);
}

#[test]
fn the_attached_apps_that_declare_a_full_screen_window_are_listed_as_such() {
    let mut vehicle = Vehicle::connect();
    vehicle.apply(Change::Listed(vec![
        declaring(music(), &[AppPart::App, AppPart::Card]),
        declaring(radio(), &[AppPart::Home]),
    ]));
    assert_eq!(vehicle.apps.full_screen_apps().count(), 0);

    for binding in [1, 2] {
        vehicle.apply(connected(binding));
        vehicle.apply(attached(binding, TrackOffer::NotOffered));
    }

    let listed: Vec<_> = vehicle.apps.full_screen_apps().collect();
    assert_eq!(listed, [(&music(), BindingId::new(1))]);
}

#[test]
fn opening_an_app_full_screen_by_name_asks_for_a_new_window_each_time() {
    let mut vehicle = attached_apps(vec![declaring(radio(), &[AppPart::App])]);

    assert_eq!(
        vehicle.apps.open_full_screen(&ProviderId::from(&radio())),
        Ok(())
    );
    assert_eq!(
        vehicle.apps.open_full_screen(&ProviderId::from(&radio())),
        Ok(())
    );

    let requests = vehicle.apps.take_window_requests();
    let opened: Vec<_> = (requests.iter())
        .map(|request| match request {
            WindowRequest::OpenApp { app, first_page } => Some((app.clone(), *first_page)),
            _ => None,
        })
        .collect();
    assert!(
        matches!(
            opened.as_slice(),
            [Some((first, one)), Some((second, other))]
                if *first == provider(&radio()) && *second == provider(&radio()) && one != other
        ),
        "{requests:?}"
    );
}

#[test]
fn an_app_that_cannot_open_full_screen_by_name_is_refused_with_its_reason() {
    let mut vehicle = attached_apps(vec![declaring(music(), &[AppPart::Card])]);

    assert_eq!(
        vehicle.apps.open_full_screen(&ProviderId::from(&music())),
        Err(OpenAppRefusal::NoAppWindow)
    );
    assert_eq!(
        vehicle.apps.open_full_screen(&ProviderId::from(&radio())),
        Err(OpenAppRefusal::NotListed)
    );
    assert_eq!(
        vehicle
            .apps
            .open_full_screen(&ProviderId::new("org.example.music")),
        Err(OpenAppRefusal::NotAServiceName)
    );
    assert_eq!(vehicle.apps.take_window_requests(), []);
}

#[test]
fn without_a_vehicle_no_app_opens_full_screen() {
    let mut apps: crate::HostedApps<super::FakeBinder> = crate::HostedApps::new(super::contract());

    assert_eq!(apps.full_screen_apps().count(), 0);
    assert_eq!(
        apps.open_full_screen(&ProviderId::from(&radio())),
        Err(OpenAppRefusal::NotListed)
    );
}
