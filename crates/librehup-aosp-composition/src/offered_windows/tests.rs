// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use lavashell_core::prelude::{Dp, Size};
use librehup_hosted_apps::{
    AppBinder, AppPart, BindingId, Change, Contract, HostedApps, HostedWindow, ListedService,
    PartDeclaration, ServiceName, TrackOffer, Version, WindowId,
};
use librehup_media_core::{MediaAction, PackageName, SourceApp};
use librehup_projection_api::SessionId;
use librehup_shell_model::{CardId, CardName, PageNumber, ProviderId, ShellWindow};

use super::{OfferedCard, OfferedWindows};
use crate::app_identities::AppIdentities;

const PERMISSION: &str = "org.example.permission.BIND_PROJECTED_APP";
const VERSION: Version = Version::new(8);

#[derive(Debug)]
struct Unreachable;

struct AcceptingBinder;

impl AppBinder for AcceptingBinder {
    type Error = Unreachable;

    fn list_apps(&mut self) -> Result<(), Unreachable> {
        Ok(())
    }

    fn bind(&mut self, _: BindingId, _: &ServiceName, _: Duration) -> Result<(), Unreachable> {
        Ok(())
    }

    fn attach(&mut self, _: BindingId) -> Result<(), Unreachable> {
        Ok(())
    }

    fn control_media(&mut self, _: BindingId, _: MediaAction) -> Result<(), Unreachable> {
        Ok(())
    }

    fn unbind(&mut self, _: BindingId) -> Result<(), Unreachable> {
        Ok(())
    }

    fn close(self) -> Result<(), Unreachable> {
        Ok(())
    }
}

fn early() -> ServiceName {
    ServiceName::new("org.example.early", "org.example.early.Projected")
}

fn late() -> ServiceName {
    ServiceName::new("org.example.late", "org.example.late.Projected")
}

fn card(app: &ServiceName, name: &str) -> CardId {
    CardId::new(ProviderId::new(app.to_string()), CardName::new(name))
}

struct Hosting {
    apps: HostedApps<AcceptingBinder>,
    identities: AppIdentities,
    offered: OfferedWindows,
}

fn identity_of(package: &PackageName) -> SourceApp {
    SourceApp {
        package: package.clone(),
        label: format!("Label of {}", package.as_str()),
        icon: None,
    }
}

impl Hosting {
    fn attached() -> Self {
        const EVERY_PART: [AppPart; 3] = [AppPart::Home, AppPart::App, AppPart::Card];
        Self::declaring([&EVERY_PART, &EVERY_PART])
    }

    fn declaring(parts: [&[AppPart]; 2]) -> Self {
        let contract = Contract {
            version: VERSION,
            bind_permission: PERMISSION.to_owned(),
        };
        let mut hosting = Self {
            apps: HostedApps::new(contract),
            identities: AppIdentities::new(),
            offered: OfferedWindows::default(),
        };
        let connected = hosting
            .apps
            .vehicle_connected(SessionId::new(1), AcceptingBinder);
        assert!(connected.is_empty());
        let listed = [(early(), parts[0]), (late(), parts[1])].map(|(name, parts)| ListedService {
            name,
            permission: Some(PERMISSION.to_owned()),
            parts: PartDeclaration::Read(parts.iter().copied().collect()),
        });
        hosting.apply(Change::Listed(listed.into()));
        for binding in [1, 2].map(BindingId::new) {
            hosting.apply(Change::Connected {
                binding,
                version: VERSION,
            });
            hosting.apply(Change::Attached {
                binding,
                track: TrackOffer::NotOffered,
            });
        }
        hosting
    }

    fn apply(&mut self, change: Change<Unreachable>) {
        let failures = self.apps.apply(change);
        assert!(failures.is_empty(), "{failures:?}");
        let attached =
            (self.apps.attached()).map(|(service, _)| PackageName::new(service.package()));
        let unread = (self.identities).read_missing(attached, |package| {
            Ok::<_, Unreachable>(identity_of(&package))
        });
        assert!(unread.is_empty(), "{unread:?}");
        self.offered.follow(&self.apps, &self.identities);
    }

    fn list(&mut self, binding: i64, names: &[&str]) {
        self.apply(Change::Cards {
            binding: BindingId::new(binding),
            names: names.iter().copied().map(CardName::new).collect(),
        });
    }

    fn shown(&self) -> Vec<CardId> {
        self.offered.shell.visible_cards().cloned().collect()
    }
}

#[test]
fn an_app_that_lists_its_cards_later_follows_the_cards_listed_before() {
    let mut hosting = Hosting::attached();

    hosting.list(2, &["clock"]);
    hosting.list(1, &["player"]);

    assert_eq!(
        hosting.shown(),
        [card(&late(), "clock"), card(&early(), "player")]
    );
}

#[test]
fn an_app_that_lists_again_keeps_the_place_of_its_cards() {
    let mut hosting = Hosting::attached();
    hosting.list(2, &["clock"]);
    hosting.list(1, &["player"]);

    hosting.list(2, &["timer", "clock"]);

    let [timer, clock] = ["timer", "clock"].map(|name| card(&late(), name));
    assert_eq!(hosting.shown(), [timer, clock, card(&early(), "player")]);
}

#[test]
fn an_app_that_goes_away_loses_its_cards() {
    let mut hosting = Hosting::attached();
    hosting.list(1, &["player"]);
    hosting.list(2, &["clock"]);

    hosting.apply(Change::Died(BindingId::new(2)));

    assert_eq!(hosting.shown(), [card(&early(), "player")]);
    assert_eq!(hosting.offered.cards.len(), 1);
}

#[test]
fn each_card_has_the_window_of_its_app_and_the_size_requested_by_it() {
    let mut hosting = Hosting::attached();
    hosting.list(1, &["player"]);
    hosting.list(2, &["clock"]);
    let player = card(&early(), "player");
    let listed = hosting.offered.cards.get(&player).copied();

    let Some(OfferedCard {
        window: HostedWindow { binding, window },
        ..
    }) = listed
    else {
        panic!("{player} is missing its window");
    };
    hosting.apply(Change::CardSize {
        binding,
        window,
        width: 300.0,
        height: 120.0,
    });

    assert_eq!(binding, BindingId::new(1));
    let requested = |card: &CardId| {
        hosting
            .offered
            .cards
            .get(card)
            .map(|offered| offered.requested)
    };
    let size = Size::new(Dp::new(300.0), Dp::new(120.0));
    assert_eq!(requested(&player), Some(Some(size)));
    assert_eq!(requested(&card(&late(), "clock")), Some(None));
}

#[test]
fn every_attached_app_that_declares_home_offers_its_home_window() {
    let mut hosting = Hosting::attached();
    let home_of = |app: &ServiceName| ShellWindow::Home(ProviderId::from(app));

    assert_eq!(
        hosting.offered.home_windows().collect::<Vec<_>>(),
        [home_of(&early()), home_of(&late())]
    );
    let bindings = [early(), late()]
        .map(|app| (hosting.offered.window_of(&home_of(&app))).map(|window| window.binding));
    assert_eq!(
        bindings,
        [1, 2].map(|binding| Some(BindingId::new(binding)))
    );
    hosting.apply(Change::Died(BindingId::new(2)));
    assert_eq!(
        hosting.offered.home_windows().collect::<Vec<_>>(),
        [home_of(&early())]
    );
    assert_eq!(hosting.offered.window_of(&home_of(&late())), None);
}

#[test]
fn a_page_of_an_attached_app_is_the_window_of_its_number_in_that_app() {
    let mut hosting = Hosting::attached();
    let page = |app: &ServiceName| ShellWindow::Page {
        app: ProviderId::from(app),
        page: PageNumber::new(40),
    };

    assert_eq!(
        hosting.offered.window_of(&page(&late())),
        Some(HostedWindow {
            binding: BindingId::new(2),
            window: WindowId::new(40),
        })
    );
    hosting.apply(Change::Died(BindingId::new(2)));
    assert_eq!(hosting.offered.window_of(&page(&late())), None);
    let beyond = ShellWindow::Page {
        app: ProviderId::from(&early()),
        page: PageNumber::new(i64::MAX),
    };
    assert_eq!(hosting.offered.window_of(&beyond), None);
}

#[test]
fn every_attached_app_is_named_by_the_identity_of_its_package_until_it_goes_away() {
    let mut hosting = Hosting::attached();
    let named = |hosting: &Hosting| -> Vec<(ProviderId, String)> {
        (hosting.offered.identities.iter())
            .map(|(provider, identity)| (provider.clone(), identity.label.clone()))
            .collect()
    };
    let label = |app: &ServiceName| identity_of(&PackageName::new(app.package())).label;
    assert_eq!(
        named(&hosting),
        [
            (ProviderId::from(&early()), label(&early())),
            (ProviderId::from(&late()), label(&late())),
        ]
    );

    hosting.apply(Change::Died(BindingId::new(2)));

    assert_eq!(
        named(&hosting),
        [(ProviderId::from(&early()), label(&early()))]
    );
}

#[test]
fn only_attached_apps_that_declare_an_app_window_open_full_screen() {
    let mut hosting = Hosting::declaring([&[AppPart::App], &[AppPart::Home, AppPart::Card]]);

    assert_eq!(
        hosting.offered.full_screen.iter().collect::<Vec<_>>(),
        [&ProviderId::from(&early())]
    );
    hosting.apply(Change::Died(BindingId::new(1)));
    assert!(hosting.offered.full_screen.is_empty());
}
