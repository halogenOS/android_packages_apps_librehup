// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::{Affine, Color, Dp, DrawCommand, InputEvent, Key, Point};
use librehup_screens_controls::STATE_CHANGE;
use librehup_screens_test_support::encloses;
use librehup_shell_model::{ActivityName, HomeApp, HomeAppsChange, HostedApp, IncludedAppKey};
use librehup_vehicle_apps::DriverSide;

use super::{Listing, OpenAppByName, Shown, TestError, TestResult, past_long_press};
use crate::{
    ActivityPlace, LaunchTarget, LaunchableActivities, LaunchableActivity, LauncherAction,
    MenuEntry, Part, ShellApp,
};

const MENU_ENTRIES: [MenuEntry; 3] = [
    MenuEntry::AddToHome,
    MenuEntry::RemoveFromHome,
    MenuEntry::Close,
];

fn gallery() -> ActivityName {
    ActivityName::new("org.example.gallery", "org.example.gallery.Main")
}

fn notes() -> ActivityName {
    ActivityName::new("org.example.notes", "org.example.notes.Main")
}

fn home(activity: ActivityName) -> HomeApp {
    HomeApp::Hosted(hosted(activity))
}

fn hosted(activity: ActivityName) -> HostedApp {
    HostedApp::Activity(activity)
}

fn listed_activities() -> LaunchableActivities {
    let listed = |name: ActivityName, label: &str| LaunchableActivity {
        name,
        label: label.to_owned(),
        icon: None,
    };
    LaunchableActivities::new(vec![listed(gallery(), "Gallery"), listed(notes(), "Notes")])
}

fn listing_activities(driver_side: DriverSide) -> Listing {
    Listing {
        activities: listed_activities(),
        ..Listing::new(driver_side)
    }
}

fn place_of(activity: &ActivityName) -> Result<ActivityPlace, TestError> {
    (listed_activities().iter())
        .find(|(_, listed)| listed.name == *activity)
        .map(|(place, _)| place)
        .ok_or(TestError::NotListed("an activity"))
}

fn menu_entries(shown: &Shown) -> Vec<MenuEntry> {
    (MENU_ENTRIES.into_iter())
        .filter(|&entry| shown.composes(Part::MenuEntry(entry)))
        .collect()
}

fn menu_shown(shown: &Shown) -> bool {
    shown.composes(Part::Menu) || shown.composes(Part::Veil)
}

fn entry_tags(shown: &Shown) -> Vec<String> {
    let listed = listed_activities();
    let apps = (shown.ids.iter()).map(|&(id, _)| Part::App(id).tag());
    let activities = (listed.iter()).map(|(place, _)| Part::Activity(place).tag());
    apps.chain(activities).collect()
}

fn focused(shown: &Shown, tag: &str) -> bool {
    (shown.screen.view().interaction_state(&tag.to_owned()))
        .is_some_and(|state| state.focus.focused)
}

impl Shown {
    fn type_key(&mut self, key: Key) -> TestResult {
        self.screen.input(InputEvent::Key { key, shift: false });
        Ok(self.screen.settle(STATE_CHANGE)?)
    }
}

#[test]
fn a_long_press_on_an_activity_offers_to_add_it_to_home_without_launching_it() -> TestResult {
    let mut shown = Shown::showing(listing_activities(DriverSide::Left))?;
    let entry = Part::Activity(place_of(&gallery())?);

    shown.long_press(entry)?;

    assert_eq!(shown.taken_actions(), []);
    assert!(shown.composes(Part::Veil));
    assert_eq!(menu_entries(&shown), [MenuEntry::AddToHome]);
    shown.tap(Part::MenuEntry(MenuEntry::AddToHome))?;
    assert_eq!(
        shown.taken_actions(),
        [LauncherAction::ChangeHome(HomeAppsChange::Add(home(
            gallery()
        )))]
    );
    assert!(!menu_shown(&shown));
    Ok(())
}

#[test]
fn a_home_app_offers_its_removal_and_an_open_app_offers_to_close() -> TestResult {
    let listing = Listing {
        open_apps: vec![OpenAppByName::Hosted(hosted(notes()))],
        home_apps: vec![home(gallery())],
        ..listing_activities(DriverSide::Left)
    };
    let mut shown = Shown::showing(listing)?;

    shown.long_press(Part::Activity(place_of(&gallery())?))?;
    assert_eq!(menu_entries(&shown), [MenuEntry::RemoveFromHome]);
    shown.tap(Part::MenuEntry(MenuEntry::RemoveFromHome))?;
    shown.long_press(Part::Activity(place_of(&notes())?))?;
    assert_eq!(
        menu_entries(&shown),
        [MenuEntry::AddToHome, MenuEntry::Close]
    );
    shown.tap(Part::MenuEntry(MenuEntry::Close))?;

    assert_eq!(
        shown.taken_actions(),
        [
            LauncherAction::ChangeHome(HomeAppsChange::Remove(home(gallery()))),
            LauncherAction::CloseApp(ShellApp::Hosted(hosted(notes()))),
        ]
    );
    Ok(())
}

#[test]
fn a_long_press_on_an_app_of_librehup_that_can_be_home_offers_to_add_it_to_home() -> TestResult {
    let mut shown = Shown::showing(Listing::new(DriverSide::Left))?;
    let alpha = Part::App(shown.id_of("Alpha")?);

    shown.long_press(alpha)?;
    assert!(menu_shown(&shown));
    shown.tap(Part::MenuEntry(MenuEntry::AddToHome))?;

    assert_eq!(
        shown.taken_actions(),
        [LauncherAction::ChangeHome(HomeAppsChange::Add(
            HomeApp::Included(IncludedAppKey::new("Alpha"))
        ))]
    );
    Ok(())
}

#[test]
fn a_long_press_on_an_app_of_librehup_that_is_home_offers_to_remove_it_and_to_close_it()
-> TestResult {
    let alpha_home = HomeApp::Included(IncludedAppKey::new("Alpha"));
    let listing = Listing {
        open_apps: vec![OpenAppByName::Included("Alpha")],
        home_apps: vec![alpha_home.clone()],
        ..Listing::new(DriverSide::Left)
    };
    let mut shown = Shown::showing(listing)?;
    let alpha = Part::App(shown.id_of("Alpha")?);

    shown.long_press(alpha)?;
    assert!(shown.composes(Part::MenuEntry(MenuEntry::Close)));
    shown.tap(Part::MenuEntry(MenuEntry::RemoveFromHome))?;

    assert_eq!(
        shown.taken_actions(),
        [LauncherAction::ChangeHome(HomeAppsChange::Remove(
            alpha_home
        ))]
    );
    Ok(())
}

#[test]
fn a_long_press_on_an_app_of_librehup_that_cannot_be_home_and_is_not_open_opens_no_menu()
-> TestResult {
    let mut shown = Shown::showing(Listing::new(DriverSide::Left))?;
    let beta = Part::App(shown.id_of("Beta")?);

    shown.long_press(beta)?;

    assert!(!menu_shown(&shown));
    assert_eq!(shown.taken_actions(), []);
    Ok(())
}

#[test]
fn a_tap_beside_the_menu_closes_it_without_launching_the_app_under_the_tap() -> TestResult {
    let mut shown = Shown::showing(listing_activities(DriverSide::Left))?;
    let beta = Part::App(shown.id_of("Beta")?);
    shown.long_press(Part::Activity(place_of(&gallery())?))?;

    shown.tap(beta)?;

    assert!(!menu_shown(&shown));
    assert_eq!(shown.taken_actions(), []);
    shown.tap(beta)?;
    let beta_id = shown.id_of("Beta")?;
    assert_eq!(
        shown.taken_actions(),
        [LauncherAction::Launch(LaunchTarget::Included(beta_id))]
    );
    Ok(())
}

#[test]
fn the_menu_opens_beside_its_entry_on_the_card_for_either_driver() -> TestResult {
    for driver_side in [DriverSide::Left, DriverSide::Right] {
        let mut shown = Shown::showing(listing_activities(driver_side))?;
        for activity in [gallery(), notes()] {
            let entry = Part::Activity(place_of(&activity)?);
            shown.long_press(entry)?;

            let (card, menu) = (shown.bounds(Part::Card)?, shown.bounds(Part::Menu)?);
            let entry = shown.bounds(entry)?;
            let disc = Dp::new(48.0);
            let post = Dp::new(16.0);
            let disc_top = entry.y + (entry.height - disc) / 2.0;
            let disc_bottom = disc_top + disc;
            assert!(encloses(card, menu), "{driver_side:?} {activity}");
            let above = menu.y + menu.height + post == disc_top;
            let below = menu.y == disc_bottom + post;
            assert!(
                above || below,
                "{driver_side:?} {activity}: menu={menu:?} entry={entry:?} disc=({disc_top:?}..{disc_bottom:?})"
            );
            shown.tap(Part::Veil)?;
        }
    }
    Ok(())
}

#[test]
fn a_finger_that_moves_away_from_its_press_opens_no_menu_however_long_it_stays() -> TestResult {
    let mut shown = Shown::showing(listing_activities(DriverSide::Left))?;
    let entry = shown.bounds(Part::Activity(place_of(&gallery())?))?;
    let moved = Point::new(entry.x + entry.width, entry.center().y);

    shown
        .screen
        .drag_and_hold(entry.center(), moved, past_long_press())?;
    shown.screen.settle(past_long_press())?;

    assert!(!menu_shown(&shown));
    assert_eq!(shown.taken_actions(), []);
    Ok(())
}

#[test]
fn escape_closes_only_the_menu_and_leaves_the_launcher_open() -> TestResult {
    let mut shown = Shown::showing(listing_activities(DriverSide::Left))?;
    shown.long_press(Part::Activity(place_of(&gallery())?))?;
    assert!(shown.menu.is_open());

    shown.type_key(Key::Escape)?;

    assert!(!menu_shown(&shown));
    assert!(!shown.menu.is_open());
    assert!(shown.composes(Part::Card));
    assert_eq!(shown.taken_actions(), []);
    Ok(())
}

#[test]
fn a_menu_closed_from_outside_the_launcher_leaves_the_launcher_open() -> TestResult {
    let mut shown = Shown::showing(listing_activities(DriverSide::Left))?;
    shown.long_press(Part::Activity(place_of(&gallery())?))?;

    shown.menu.close();
    shown.screen.settle(STATE_CHANGE)?;

    assert!(!menu_shown(&shown));
    assert!(shown.composes(Part::Card));
    assert_eq!(shown.taken_actions(), []);
    Ok(())
}

#[test]
fn while_the_menu_is_open_keyboard_focus_and_activation_never_reach_the_entries_behind_it()
-> TestResult {
    let mut shown = Shown::showing(listing_activities(DriverSide::Left))?;
    let entries = entry_tags(&shown);
    shown.long_press(Part::Activity(place_of(&gallery())?))?;

    let moves = [Key::Tab, Key::Down, Key::Right, Key::Up, Key::Left];
    for key in moves.into_iter().cycle().take(entries.len() * 2) {
        shown.type_key(key)?;
        let reached: Vec<&String> = (entries.iter())
            .filter(|tag| focused(&shown, tag))
            .collect();
        assert_eq!(reached, Vec::<&String>::new(), "after {key:?}");
    }
    assert!(focused(
        &shown,
        &Part::MenuEntry(MenuEntry::AddToHome).tag()
    ));
    shown.type_key(Key::Enter)?;

    assert_eq!(
        shown.taken_actions(),
        [LauncherAction::ChangeHome(HomeAppsChange::Add(home(
            gallery()
        )))]
    );
    assert!(!menu_shown(&shown));
    Ok(())
}

#[test]
fn a_menu_left_open_for_an_app_the_launcher_no_longer_lists_is_closed() -> TestResult {
    let mut shown = Shown::showing(listing_activities(DriverSide::Left))?;
    let gone = ActivityName::new("org.example.gone", "org.example.gone.Main");

    shown.menu.open_for(LaunchTarget::Activity(gone));
    shown.screen.settle(STATE_CHANGE)?;

    assert!(!shown.menu.is_open());
    assert!(!menu_shown(&shown));
    Ok(())
}

#[test]
fn the_menu_key_opens_the_menu_of_the_focused_activity_without_launching_it() -> TestResult {
    let mut shown = Shown::showing(listing_activities(DriverSide::Left))?;
    let gallery_entry = Part::Activity(place_of(&gallery())?).tag();
    let entries = entry_tags(&shown).len();
    for _ in 0..entries {
        if focused(&shown, &gallery_entry) {
            break;
        }
        shown.type_key(Key::Tab)?;
    }
    assert!(focused(&shown, &gallery_entry));

    shown.type_key(Key::Menu)?;

    assert_eq!(menu_entries(&shown), [MenuEntry::AddToHome]);
    assert_eq!(shown.taken_actions(), []);
    Ok(())
}

#[test]
fn a_long_press_on_an_activity_in_an_overflowing_scroll_opens_its_menu_stationary_and_after_scrolling()
-> TestResult {
    let activities = LaunchableActivities::new(
        (0..30)
            .map(|index| LaunchableActivity {
                name: ActivityName::new(format!("org.example.app{index}"), "Main"),
                label: format!("App {index:02}"),
                icon: None,
            })
            .collect(),
    );
    let places: Vec<_> = activities.iter().map(|(place, _)| place).collect();
    let first = Part::Activity(places[0]);
    let mut shown = Shown::showing(Listing {
        activities,
        ..Listing::new(DriverSide::Left)
    })?;

    shown.long_press(first)?;
    assert!(
        shown.composes(Part::Menu),
        "menu did not open on stationary long press in overflowing scroll"
    );
    assert_eq!(menu_entries(&shown), [MenuEntry::AddToHome]);
    assert_eq!(shown.taken_actions(), []);
    shown.tap(Part::Veil)?;
    assert!(!menu_shown(&shown));

    let card = shown.bounds(Part::Card)?;
    let middle = card.center();
    let dragged = Point::new(middle.x - card.width / 2.0, middle.y);
    shown.screen.swipe(middle, dragged)?;
    shown.screen.settle(super::SWIPE_FLING)?;

    let visible = places
        .iter()
        .copied()
        .map(Part::Activity)
        .find(|&part| {
            shown
                .bounds(part)
                .is_ok_and(|bounds| encloses(card, bounds))
        })
        .ok_or(TestError::NotListed("visible activity after scroll"))?;
    shown.long_press(visible)?;
    assert!(
        shown.composes(Part::Menu),
        "menu did not open on long press after scrolling in overflowing scroll"
    );
    assert_eq!(menu_entries(&shown), [MenuEntry::AddToHome]);
    assert_eq!(shown.taken_actions(), []);
    Ok(())
}

#[test]
fn a_long_press_on_an_open_apps_row_entry_opens_its_menu_above_its_disc_without_switching()
-> TestResult {
    let listing = Listing {
        open_apps: vec![OpenAppByName::Hosted(hosted(notes()))],
        ..listing_activities(DriverSide::Left)
    };
    let mut shown = Shown::showing(listing)?;
    let open_app = Part::OpenApp { last_used: 0 };

    shown.long_press(open_app)?;

    assert_eq!(shown.taken_actions(), []);
    assert!(shown.composes(Part::Veil));
    assert_eq!(
        menu_entries(&shown),
        [MenuEntry::AddToHome, MenuEntry::Close]
    );
    let (card, entry, menu) = (
        shown.bounds(Part::Card)?,
        shown.bounds(open_app)?,
        shown.bounds(Part::Menu)?,
    );
    assert!(encloses(card, menu));
    assert!(
        menu.y + menu.height <= entry.y,
        "expected open-apps menu above its disc: {menu:?} {entry:?}"
    );

    shown.tap(Part::MenuEntry(MenuEntry::Close))?;
    assert_eq!(
        shown.taken_actions(),
        [LauncherAction::CloseApp(ShellApp::Hosted(hosted(notes())))]
    );
    assert!(!menu_shown(&shown));
    Ok(())
}

#[test]
fn a_partially_clipped_column_scrolls_into_view_when_long_pressed() -> TestResult {
    let activities = LaunchableActivities::new(
        (0..24)
            .map(|index| LaunchableActivity {
                name: ActivityName::new(format!("org.example.app{index:02}"), "Main"),
                label: format!("App {index:02}"),
                icon: None,
            })
            .collect(),
    );
    let places: Vec<_> = activities.iter().map(|(place, _)| place).collect();
    let mut shown = Shown::showing(Listing {
        activities,
        ..Listing::new(DriverSide::Left)
    })?;
    let card = shown.bounds(Part::Card)?;
    let partial = places
        .iter()
        .copied()
        .map(Part::Activity)
        .find(|&part| {
            shown.bounds(part).is_ok_and(|bounds| {
                bounds.x < card.x + card.width && bounds.x + bounds.width > card.x + card.width
            })
        })
        .ok_or(TestError::NotListed("partially clipped activity"))?;
    let before = shown.bounds(partial)?;
    let visible_left = before.x + (card.x + card.width - before.x) / 2.0;
    let press_at = Point::new(visible_left, before.center().y);

    shown
        .screen
        .drag_and_hold(press_at, press_at, past_long_press())?;
    shown.screen.settle(super::SWIPE_FLING)?;

    assert!(shown.composes(Part::Menu));
    assert_eq!(shown.taken_actions(), []);
    let after = shown.bounds(partial)?;
    assert!(
        encloses(card, after),
        "expected clipped column to reveal inside card: card={card:?} before={before:?} after={after:?}"
    );
    Ok(())
}

fn text_color(shown: &Shown, label: &str) -> Option<Color> {
    (shown.screen.commands().into_iter()).find_map(|command| match command {
        DrawCommand::Text { text, style, .. } if text == label => Some(style.color),
        _ => None,
    })
}

fn has_scale(shown: &Shown, expected: f64) -> bool {
    (shown.screen.commands().into_iter()).any(|command| match command {
        DrawCommand::Transform(Affine { xx, .. }) => (xx - expected).abs() < 1e-6,
        _ => false,
    })
}

#[test]
fn a_board_entry_shows_held_feedback_while_pressed_and_cancels_when_dragged_into_scroll()
-> TestResult {
    let activities = LaunchableActivities::new(
        (0..24)
            .map(|index| LaunchableActivity {
                name: ActivityName::new(format!("org.example.app{index:02}"), "Main"),
                label: format!("App {index:02}"),
                icon: None,
            })
            .collect(),
    );
    let places: Vec<_> = activities.iter().map(|(place, _)| place).collect();
    let first = Part::Activity(places[0]);
    let mut shown = Shown::showing(Listing {
        activities,
        ..Listing::new(DriverSide::Left)
    })?;
    let colors = shown.theme.colors;
    let entry = shown.bounds(first)?;
    let start = entry.center();
    assert!(!has_scale(&shown, 0.94));
    assert_eq!(text_color(&shown, "App 00"), Some(colors.on_surface));

    shown.screen.touch_down(&first.tag())?;
    shown.screen.advance(STATE_CHANGE)?;
    assert!(!menu_shown(&shown));
    assert!(has_scale(&shown, 0.94));
    assert_eq!(text_color(&shown, "App 00"), Some(colors.primary));

    shown.screen.touch_up(&first.tag())?;
    shown.screen.settle(STATE_CHANGE)?;
    assert!(!has_scale(&shown, 0.94));
    assert_eq!(text_color(&shown, "App 00"), Some(colors.on_surface));
    assert_eq!(shown.taken_actions().len(), 1);

    let dragged = Point::new(start.x - entry.width / 2.0, start.y);
    shown
        .screen
        .drag_and_hold(start, dragged, past_long_press())?;
    shown.screen.settle(STATE_CHANGE)?;

    assert!(!menu_shown(&shown));
    assert!(!has_scale(&shown, 0.94));
    assert_eq!(text_color(&shown, "App 00"), Some(colors.on_surface));
    assert_eq!(shown.taken_actions(), []);
    Ok(())
}
