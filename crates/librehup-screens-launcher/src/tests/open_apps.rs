// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::{Dp, Size};
use librehup_screens_test_support::encloses;
use librehup_shell_model::{ActivityName, HostedApp, ProviderId};
use librehup_vehicle_apps::DriverSide;

use super::{Listing, OpenAppByName, SCREEN, Shown, TestError, TestResult};
use crate::{
    LaunchableActivities, LaunchableActivity, LauncherAction, Part, ProjectedApp, ProjectedApps,
    ShellApp,
};

fn gallery() -> HostedApp {
    HostedApp::Activity(ActivityName::new(
        "org.example.gallery",
        "org.example.gallery.Main",
    ))
}

fn transit_provider() -> ProviderId {
    ProviderId::new("org.example.transit/org.example.transit.ProjectedApp")
}

fn transit() -> HostedApp {
    HostedApp::Projected(transit_provider())
}

fn accessible_name(shown: &Shown, part: Part) -> Result<Option<String>, TestError> {
    let bounds = shown.bounds(part)?;
    let nodes = shown.screen.view().accessibility().nodes.values();
    Ok((nodes.filter(|node| node.bounds == bounds)).find_map(|node| node.name.clone()))
}

type OpenAppNames = (Option<String>, Option<String>);

fn named_open_apps(shown: &Shown, open: usize) -> Result<Vec<OpenAppNames>, TestError> {
    (0..open)
        .map(|last_used| {
            let name = accessible_name(shown, Part::OpenApp { last_used })?;
            let close = accessible_name(shown, Part::CloseOpenApp { last_used })?;
            Ok((name, close))
        })
        .collect()
}

fn names(app: &str, close: &str) -> OpenAppNames {
    (Some(app.to_owned()), Some(close.to_owned()))
}

fn listing_open(driver_side: DriverSide, open_apps: Vec<OpenAppByName>) -> Listing {
    Listing {
        open_apps,
        ..Listing::new(driver_side)
    }
}

fn three_open_apps() -> Vec<OpenAppByName> {
    vec![
        OpenAppByName::Hosted(gallery()),
        OpenAppByName::Included("Delta"),
        OpenAppByName::Hosted(transit()),
    ]
}

#[test]
fn the_open_apps_row_is_left_out_while_no_app_is_open() -> TestResult {
    let shown = Shown::new(DriverSide::Left)?;

    assert!(!shown.composes(Part::OpenApps));
    assert!(!shown.composes(Part::OpenApp { last_used: 0 }));
    Ok(())
}

#[test]
fn the_open_apps_lie_along_the_bottom_of_the_card_under_every_entry() -> TestResult {
    for driver_side in [DriverSide::Left, DriverSide::Right] {
        let shown = Shown::showing(listing_open(driver_side, three_open_apps()))?;
        let (card, row) = (shown.bounds(Part::Card)?, shown.bounds(Part::OpenApps)?);

        assert!(encloses(card, row), "{driver_side:?}");
        assert_eq!(row.y + row.height, card.y + card.height, "{driver_side:?}");
        for &(id, name) in &shown.ids {
            let entry = shown.bounds(Part::App(id))?;
            assert!(entry.y + entry.height <= row.y, "{driver_side:?} {name}");
        }
        for last_used in 0..3 {
            let slot = shown.bounds(Part::OpenApp { last_used })?;
            assert!(encloses(row, slot), "{driver_side:?} {last_used}");
        }
    }
    Ok(())
}

#[test]
fn the_last_used_open_app_lies_nearest_the_driver() -> TestResult {
    for driver_side in [DriverSide::Left, DriverSide::Right] {
        let shown = Shown::showing(listing_open(driver_side, three_open_apps()))?;
        let places = (0..3)
            .map(|last_used| shown.bounds(Part::OpenApp { last_used }))
            .collect::<Result<Vec<_>, _>>()?;
        let card = shown.bounds(Part::Card)?;

        let toward_the_driver = |earlier: f64, later: f64| match driver_side {
            DriverSide::Left => earlier < later,
            DriverSide::Right => earlier > later,
        };
        assert!(
            (places.windows(2)).all(|pair| toward_the_driver(pair[0].x.get(), pair[1].x.get())),
            "{driver_side:?}: {places:?}"
        );
        let (first, card_middle) = (places[0].center().x, card.center().x);
        assert!(
            toward_the_driver(first.get(), card_middle.get()),
            "{driver_side:?}"
        );
    }
    Ok(())
}

#[test]
fn a_tap_on_an_open_app_shows_it_and_a_tap_on_its_close_button_closes_it() -> TestResult {
    let mut shown = Shown::showing(listing_open(DriverSide::Left, three_open_apps()))?;
    let delta = shown.id_of("Delta")?;

    shown.tap(Part::OpenApp { last_used: 0 })?;
    shown.tap(Part::CloseOpenApp { last_used: 1 })?;
    shown.tap(Part::OpenApp { last_used: 2 })?;

    assert_eq!(
        shown.taken_actions(),
        [
            LauncherAction::ShowOpenApp(ShellApp::Hosted(gallery())),
            LauncherAction::CloseApp(ShellApp::Included(delta)),
            LauncherAction::ShowOpenApp(ShellApp::Hosted(transit())),
        ]
    );
    Ok(())
}

const MANY_OPEN: usize = 40;

fn many_open_apps() -> Vec<OpenAppByName> {
    (0..MANY_OPEN)
        .map(|index| {
            let provider = ProviderId::new(format!("org.example.app{index}"));
            OpenAppByName::Hosted(HostedApp::Projected(provider))
        })
        .collect()
}

fn open_slots_shown(shown: &Shown) -> Vec<usize> {
    (0..MANY_OPEN)
        .filter(|&last_used| shown.composes(Part::OpenApp { last_used }))
        .collect()
}

fn card_width_holding(slots: usize) -> Result<Dp, TestError> {
    let wide = Shown::showing(listing_open(DriverSide::Left, many_open_apps()))?;
    let card = wide.bounds(Part::Card)?;
    let first = wide.bounds(Part::OpenApp { last_used: 0 })?;
    let second = wide.bounds(Part::OpenApp { last_used: 1 })?;
    let first_close = wide.bounds(Part::CloseOpenApp { last_used: 0 })?;
    let inset = first.x - card.x;
    let slot = first_close.x + first_close.width - first.x;
    let gap = second.x - first.x - slot;
    let row = (1..slots).fold(slot, |row, _| row + gap + slot);
    Ok(inset * 2.0 + row)
}

#[test]
fn at_the_card_width_that_holds_exactly_some_open_apps_each_lies_whole_on_the_card() -> TestResult {
    let slots = 10;
    let exact = card_width_holding(slots)?;
    let margins = SCREEN.width - Shown::new(DriverSide::Left)?.bounds(Part::Card)?.width;
    for driver_side in [DriverSide::Left, DriverSide::Right] {
        for (card_width, held) in [(exact, slots), (exact - Dp::new(1.0), slots - 1)] {
            let listing = Listing {
                screen: Size::new(card_width + margins, SCREEN.height),
                ..listing_open(driver_side, many_open_apps())
            };
            let shown = Shown::showing(listing)?;
            let card = shown.bounds(Part::Card)?;
            assert_eq!(card.width, card_width, "{driver_side:?}");

            let shown_slots = open_slots_shown(&shown);
            assert_eq!(
                shown_slots,
                (0..held).collect::<Vec<_>>(),
                "{driver_side:?}"
            );
            for last_used in shown_slots {
                for part in [
                    Part::OpenApp { last_used },
                    Part::CloseOpenApp { last_used },
                ] {
                    let place = shown.bounds(part)?;
                    assert!(
                        encloses(card, place),
                        "{driver_side:?} {card_width:?}: {part:?} {place:?} {card:?}"
                    );
                }
            }
        }
    }
    Ok(())
}

#[test]
fn open_apps_beyond_the_width_of_the_card_are_left_out_of_the_row() -> TestResult {
    let shown = Shown::showing(listing_open(DriverSide::Left, many_open_apps()))?;
    let row = shown.bounds(Part::OpenApps)?;

    let shown_slots = open_slots_shown(&shown);

    assert_ne!(shown_slots, []);
    assert!(shown_slots.len() < MANY_OPEN);
    assert_eq!(shown_slots, (0..shown_slots.len()).collect::<Vec<_>>());
    for last_used in shown_slots {
        let close = shown.bounds(Part::CloseOpenApp { last_used })?;
        assert!(encloses(row, close), "{last_used}");
    }
    Ok(())
}

#[test]
fn every_open_app_is_named_as_the_device_names_it_and_its_close_button_names_it_too() -> TestResult
{
    let listing = Listing {
        activities: LaunchableActivities::new(vec![LaunchableActivity {
            name: ActivityName::new("org.example.gallery", "org.example.gallery.Main"),
            label: "Gallery".to_owned(),
            icon: None,
        }]),
        projected_apps: ProjectedApps::new(vec![ProjectedApp {
            provider: transit_provider(),
            label: "Transit".to_owned(),
            icon: None,
            opens_full_screen: false,
            offers_home: false,
        }]),
        ..listing_open(DriverSide::Left, three_open_apps())
    };
    let shown = Shown::showing(listing)?;

    assert_eq!(
        named_open_apps(&shown, 3)?,
        [
            names("Gallery", "Close Gallery"),
            names("Delta", "Close Delta"),
            names("Transit", "Close Transit"),
        ]
    );
    Ok(())
}

#[test]
fn an_open_projected_app_the_device_gave_no_name_for_is_named_by_its_provider() -> TestResult {
    let shown = Shown::showing(listing_open(
        DriverSide::Left,
        vec![OpenAppByName::Hosted(transit())],
    ))?;
    let provider = transit_provider().as_str().to_owned();

    assert_eq!(
        named_open_apps(&shown, 1)?,
        [names(&provider, &format!("Close {provider}"))]
    );
    Ok(())
}

#[test]
fn a_card_too_narrow_for_any_open_app_lists_its_entries_as_if_no_app_were_open() -> TestResult {
    let narrow = |open_apps| Listing {
        screen: Size::new(Dp::new(120.0), SCREEN.height),
        ..listing_open(DriverSide::Left, open_apps)
    };
    let none_open = Shown::showing(narrow(Vec::new()))?;
    let open = Shown::showing(narrow(vec![OpenAppByName::Hosted(gallery())]))?;

    assert!(!open.composes(Part::OpenApps));
    for &(id, name) in &none_open.ids {
        assert_eq!(
            open.bounds(Part::App(id))?,
            none_open.bounds(Part::App(id))?,
            "{name}"
        );
    }
    Ok(())
}
