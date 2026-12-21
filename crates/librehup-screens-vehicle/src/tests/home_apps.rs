// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::cell::Cell;
use std::rc::Rc;

use lavashell_components::UiExt;
use lavashell_core::prelude::{Modifier, PointerPhase, Ui};
use librehup_hosted_windows::WindowRole;
use librehup_projection_api::ShellKey;
use librehup_screens_launcher::LaunchableActivity;
use librehup_screens_theme::VehicleTheme;
use librehup_screens_vehicle_home::{
    CardContents, FixedCardContent, FixedFrame, ShownContent, WindowContents,
};
use librehup_settings_core::{DisplayChoice, DisplaySettings, DriverSide};
use librehup_shell_model::{
    ActivityName, HomeApp, HomeApps, HomeAppsChange, HostedApp, IncludedAppKey, ProviderId,
    RememberedHomeApps, Shell, ShellWindow,
};

use super::hosted_activities::{gallery as gallery_activity, gallery_page};
use super::hosted_windows::{
    TaggedWindow, bottom_bar_on_the_left, drawn, frame_of, gallery as gallery_provider, later_card,
    taskbar_height, wide_pixels,
};
use super::{Listed, TestError, TestResult, Vehicle, WIDE, card, hosted_change, nothing_on_home};
use crate::VehiclePart;

fn transit() -> ProviderId {
    ProviderId::new("org.example.transit")
}

fn projected(provider: ProviderId) -> HostedApp {
    HostedApp::Projected(provider)
}

fn activity() -> HostedApp {
    HostedApp::Activity(gallery_activity())
}

fn home_of(app: HostedApp) -> ShellWindow<HostedApp> {
    ShellWindow::Home(app)
}

fn listed_gallery() -> LaunchableActivity {
    LaunchableActivity {
        name: gallery_activity(),
        label: "Gallery".to_owned(),
        icon: None,
    }
}

fn vehicle_remembering(
    activities: Vec<LaunchableActivity>,
    home_apps: HomeApps<HomeApp>,
) -> Result<Vehicle, TestError> {
    vehicle_shown_with(bottom_bar_on_the_left(), activities, home_apps)
}

fn vehicle_shown_with(
    display: DisplaySettings,
    activities: Vec<LaunchableActivity>,
    home_apps: HomeApps<HomeApp>,
) -> Result<Vehicle, TestError> {
    let listed = Listed {
        apps: Vec::new(),
        activities,
        cards_on_home: nothing_on_home(),
        home_apps,
    };
    let mut vehicle = Vehicle::listing(WIDE, display, listed)?;
    vehicle.settle()?;
    Ok(vehicle)
}

fn vehicle_listing_gallery() -> Result<Vehicle, TestError> {
    vehicle_remembering(vec![listed_gallery()], HomeApps::new())
}

fn remembering(
    listed: Vec<HostedApp>,
    active: Option<HostedApp>,
    hidden: bool,
) -> HomeApps<HomeApp> {
    HomeApps::restored(RememberedHomeApps {
        listed: listed.into_iter().map(HomeApp::Hosted).collect(),
        removed: Vec::new(),
        active: active.map(HomeApp::Hosted),
        hidden,
    })
}

fn vehicle_with_ended_activity_home() -> Result<Vehicle, TestError> {
    let mut vehicle = vehicle_listing_gallery()?;
    change(&mut vehicle, HomeAppsChange::Select(activity()))?;
    vehicle.screen.end_activity(gallery_activity())?;
    vehicle.settle()?;
    Ok(vehicle)
}

fn show_tagged_windows(vehicle: &mut Vehicle, windows: &[ShellWindow<HostedApp>]) -> TestResult {
    let contents = windows.iter().map(|window| {
        let content: Rc<dyn FixedCardContent> = Rc::new(TaggedWindow(drawn(window)));
        (window.clone(), content)
    });
    vehicle
        .screen
        .set_window_contents(WindowContents::from_iter(contents));
    vehicle.settle()
}

fn shown_home_windows(vehicle: &mut Vehicle) -> Result<Vec<ShellWindow<HostedApp>>, TestError> {
    let frames = vehicle.hosted_frames()?;
    Ok((frames.into_iter())
        .filter(|frame| matches!(frame.window, ShellWindow::Home(_)))
        .map(|frame| frame.window)
        .collect())
}

fn page_windows(vehicle: &mut Vehicle) -> Result<Vec<ShellWindow<HostedApp>>, TestError> {
    let frames = vehicle.hosted_frames()?;
    Ok((frames.into_iter())
        .filter(|frame| matches!(frame.window, ShellWindow::Page { .. }))
        .map(|frame| frame.window)
        .collect())
}

fn change(vehicle: &mut Vehicle, change: HomeAppsChange<HostedApp>) -> TestResult {
    vehicle.home_apps.change(hosted_change(change));
    vehicle.settle()
}

struct TouchedWindow {
    tag: String,
    presses: Rc<Cell<usize>>,
}

impl FixedCardContent for TouchedWindow {
    fn compose(&self, ui: &mut Ui, _: &VehicleTheme, _: &FixedFrame) {
        let presses = Rc::clone(&self.presses);
        let whole = Modifier::new()
            .fill_max_width()
            .fill_max_height()
            .tag(self.tag.clone())
            .on_pointer(move |input| {
                if matches!(input.phase, PointerPhase::Pressed) {
                    presses.set(presses.get() + 1);
                }
            });
        ui.space(whole);
    }
}

const HOME_TAG: &str = "touched home";
const CARD_TAG: &str = "touched card";

fn touched(tag: &str) -> (Rc<dyn FixedCardContent>, Rc<Cell<usize>>) {
    let presses = Rc::new(Cell::new(0));
    let content = Rc::new(TouchedWindow {
        tag: tag.to_owned(),
        presses: Rc::clone(&presses),
    });
    (content, presses)
}

#[test]
fn an_activity_home_app_draws_under_the_cards_inset_by_the_card_column_and_the_taskbar()
-> TestResult {
    let mut vehicle = vehicle_listing_gallery()?;

    change(&mut vehicle, HomeAppsChange::Select(activity()))?;
    show_tagged_windows(&mut vehicle, &[home_of(activity())])?;

    assert!(vehicle.composes(&drawn(&home_of(activity()))));
    let cards = vehicle.bounds(&VehiclePart::Cards.tag())?;
    let content = WIDE.content()?;
    assert_eq!(cards.x + cards.width, content.x + content.width);
    assert!(cards.width < content.width);
    let frame = frame_of(&mut vehicle, &home_of(activity()))?;
    assert_eq!(frame.role, WindowRole::Home);
    assert!(frame.shown);
    assert_eq!(
        (frame.frame.pixels.width, frame.frame.pixels.height),
        (WIDE.shown.width, WIDE.shown.height)
    );
    let insets = frame.insets;
    assert_eq!(f64::from(insets.visible.right), wide_pixels(cards.width));
    assert_eq!(f64::from(insets.stable.right), wide_pixels(cards.width));
    assert_eq!(f64::from(insets.visible.bottom), taskbar_height(&vehicle)?);
    assert_eq!(insets.visible.left, 0);
    Ok(())
}

#[test]
fn for_a_right_hand_driver_an_activity_home_app_is_inset_on_the_left_by_the_card_column()
-> TestResult {
    let right_hand = bottom_bar_on_the_left().with(DisplayChoice::DriverSide(DriverSide::Right));
    let mut vehicle = vehicle_shown_with(right_hand, vec![listed_gallery()], HomeApps::new())?;

    change(&mut vehicle, HomeAppsChange::Select(activity()))?;
    show_tagged_windows(&mut vehicle, &[home_of(activity())])?;

    let cards = vehicle.bounds(&VehiclePart::Cards.tag())?;
    let content = WIDE.content()?;
    assert_eq!(cards.x, content.x);
    assert!(cards.width < content.width);
    let insets = frame_of(&mut vehicle, &home_of(activity()))?.insets;
    assert_eq!(f64::from(insets.visible.left), wide_pixels(cards.width));
    assert_eq!(f64::from(insets.stable.left), wide_pixels(cards.width));
    assert_eq!(f64::from(insets.visible.bottom), taskbar_height(&vehicle)?);
    assert_eq!(insets.visible.right, 0);
    Ok(())
}

#[test]
fn a_touch_beside_the_cards_reaches_the_home_app_and_a_touch_on_a_card_does_not() -> TestResult {
    let mut vehicle = vehicle_remembering(Vec::new(), HomeApps::new())?;
    vehicle.screen.set_offered_homes(vec![gallery_provider()]);
    change(
        &mut vehicle,
        HomeAppsChange::Add(projected(gallery_provider())),
    )?;
    let home = home_of(projected(gallery_provider()));
    let (home_content, home_presses) = touched(HOME_TAG);
    vehicle
        .screen
        .set_window_contents(WindowContents::from_iter([(home, home_content)]));
    let mut shell = Shell::new();
    shell.register_card(card(), 0, true)?;
    shell.register_card(later_card(), 1, true)?;
    vehicle.screen.set_shell(shell);
    let (card_content, card_presses) = touched(CARD_TAG);
    let fixed = ShownContent::Fixed {
        requested: None,
        content: card_content,
    };
    (vehicle.screen).set_card_contents(CardContents::from_iter([(later_card(), fixed)]));
    vehicle.settle()?;

    vehicle.tap(&HOME_TAG.to_owned())?;
    vehicle.tap(&CARD_TAG.to_owned())?;

    assert_eq!((home_presses.get(), card_presses.get()), (1, 1));
    Ok(())
}

#[test]
fn back_reaches_an_activity_home_whose_end_leaves_the_cards_until_it_launches_again() -> TestResult
{
    let mut vehicle = vehicle_listing_gallery()?;
    change(&mut vehicle, HomeAppsChange::Select(activity()))?;

    vehicle.screen.press_key(ShellKey::Back);
    vehicle.settle()?;
    assert_eq!(vehicle.backs.take(), [home_of(activity())]);

    vehicle.screen.end_activity(gallery_activity())?;
    vehicle.settle()?;
    assert_eq!(shown_home_windows(&mut vehicle)?, []);
    vehicle.screen.set_offered_homes(Vec::new());
    vehicle.settle()?;
    assert_eq!(shown_home_windows(&mut vehicle)?, []);

    vehicle.launch(&gallery_activity())?;
    assert_eq!(shown_home_windows(&mut vehicle)?, [home_of(activity())]);
    assert_eq!(page_windows(&mut vehicle)?, []);
    Ok(())
}

#[test]
fn an_ended_activity_home_that_home_lets_go_of_opens_as_a_page_when_launched() -> TestResult {
    for letting_go in [HomeAppsChange::Hide, HomeAppsChange::Remove(activity())] {
        let mut vehicle = vehicle_with_ended_activity_home()?;
        change(&mut vehicle, letting_go)?;

        vehicle.launch(&gallery_activity())?;

        assert_eq!(shown_home_windows(&mut vehicle)?, []);
        assert_eq!(page_windows(&mut vehicle)?, [gallery_page()]);
    }
    Ok(())
}

#[test]
fn an_ended_activity_home_opens_again_when_hidden_home_shows_again() -> TestResult {
    let mut vehicle = vehicle_with_ended_activity_home()?;
    change(&mut vehicle, HomeAppsChange::Hide)?;

    change(&mut vehicle, HomeAppsChange::Show)?;

    assert_eq!(shown_home_windows(&mut vehicle)?, [home_of(activity())]);
    Ok(())
}

#[test]
fn launching_the_activity_that_home_holds_shows_home_instead_of_a_second_window() -> TestResult {
    let mut vehicle = vehicle_listing_gallery()?;
    change(&mut vehicle, HomeAppsChange::Select(activity()))?;
    vehicle.screen.set_offered_homes(vec![transit()]);
    vehicle.settle()?;

    vehicle.launch(&gallery_activity())?;

    let frames = vehicle.hosted_frames()?;
    let [home] = frames.as_slice() else {
        panic!("only home is hosted: {frames:?}");
    };
    assert_eq!(home.window, home_of(activity()));
    assert!(home.shown);
    Ok(())
}

#[test]
fn an_activity_open_as_a_page_moves_to_home_when_home_holds_it() -> TestResult {
    let mut vehicle = vehicle_listing_gallery()?;
    vehicle.launch(&gallery_activity())?;
    assert_eq!(page_windows(&mut vehicle)?, [gallery_page()]);

    change(&mut vehicle, HomeAppsChange::Select(activity()))?;

    assert_eq!(page_windows(&mut vehicle)?, []);
    assert_eq!(shown_home_windows(&mut vehicle)?, [home_of(activity())]);
    Ok(())
}

#[test]
fn home_holds_the_selected_app_shows_only_the_cards_while_hidden_and_falls_back_on_removal()
-> TestResult {
    let mut vehicle = vehicle_listing_gallery()?;
    vehicle
        .screen
        .set_offered_homes(vec![gallery_provider(), transit()]);
    change(
        &mut vehicle,
        HomeAppsChange::Add(projected(gallery_provider())),
    )?;
    change(&mut vehicle, HomeAppsChange::Add(projected(transit())))?;
    assert_eq!(
        shown_home_windows(&mut vehicle)?,
        [home_of(projected(gallery_provider()))]
    );

    change(&mut vehicle, HomeAppsChange::Select(projected(transit())))?;
    assert_eq!(
        shown_home_windows(&mut vehicle)?,
        [home_of(projected(transit()))]
    );

    change(&mut vehicle, HomeAppsChange::Hide)?;
    assert_eq!(shown_home_windows(&mut vehicle)?, []);
    let cards = vehicle.bounds(&VehiclePart::Cards.tag())?;
    assert_eq!(cards.width, WIDE.content()?.width);

    change(&mut vehicle, HomeAppsChange::ToggleHidden)?;
    assert_eq!(
        shown_home_windows(&mut vehicle)?,
        [home_of(projected(transit()))]
    );

    change(&mut vehicle, HomeAppsChange::Remove(projected(transit())))?;
    assert_eq!(
        shown_home_windows(&mut vehicle)?,
        [home_of(projected(gallery_provider()))]
    );
    let kept = vehicle.kept_home_apps.borrow();
    let last = kept
        .last()
        .ok_or_else(|| TestError::NotListed("a kept change".into()))?;
    assert_eq!(
        last.listed(),
        [HomeApp::Hosted(projected(gallery_provider()))]
    );
    assert_eq!(last.removed(), [HomeApp::Hosted(projected(transit()))]);
    Ok(())
}

#[test]
fn projected_apps_offering_home_stay_off_home_until_explicitly_added() -> TestResult {
    let mut vehicle = vehicle_remembering(Vec::new(), HomeApps::new())?;
    let settings = HomeApp::Included(IncludedAppKey::new("settings"));

    vehicle.screen.set_offered_homes(vec![transit()]);
    vehicle.settle()?;
    assert!(vehicle.home_apps.with(|apps| apps.listed().is_empty()));
    assert!(vehicle.kept_home_apps.borrow().is_empty());
    assert_eq!(shown_home_windows(&mut vehicle)?, []);
    let available: Vec<HomeApp> = vehicle
        .available_homes
        .with(|apps| apps.iter().map(|entry| entry.app.clone()).collect());
    assert_eq!(
        available,
        [HomeApp::Hosted(projected(transit())), settings.clone()]
    );

    change(&mut vehicle, HomeAppsChange::Add(projected(transit())))?;
    assert_eq!(
        shown_home_windows(&mut vehicle)?,
        [home_of(projected(transit()))]
    );
    let available_after_add: Vec<HomeApp> = vehicle
        .available_homes
        .with(|apps| apps.iter().map(|entry| entry.app.clone()).collect());
    assert_eq!(
        available_after_add,
        [HomeApp::Hosted(projected(transit())), settings.clone()]
    );

    change(&mut vehicle, HomeAppsChange::Remove(projected(transit())))?;
    vehicle.screen.set_offered_homes(vec![transit()]);
    vehicle.settle()?;
    assert_eq!(vehicle.kept_home_apps.borrow().len(), 2);
    assert_eq!(shown_home_windows(&mut vehicle)?, []);
    let available_after_remove: Vec<HomeApp> = vehicle
        .available_homes
        .with(|apps| apps.iter().map(|entry| entry.app.clone()).collect());
    assert_eq!(
        available_after_remove,
        [HomeApp::Hosted(projected(transit())), settings]
    );
    Ok(())
}

#[test]
fn a_remembered_home_app_that_is_not_offered_leaves_home_to_the_others_until_it_comes_back()
-> TestResult {
    let uninstalled = HostedApp::Activity(ActivityName::new(
        "org.example.uninstalled",
        "org.example.uninstalled.Main",
    ));
    let remembered = remembering(
        vec![projected(transit()), uninstalled.clone(), activity()],
        Some(uninstalled.clone()),
        false,
    );
    let mut vehicle = vehicle_remembering(vec![listed_gallery()], remembered.clone())?;

    assert_eq!(shown_home_windows(&mut vehicle)?, [home_of(activity())]);
    vehicle.screen.set_offered_homes(vec![transit()]);
    vehicle.settle()?;
    assert_eq!(
        shown_home_windows(&mut vehicle)?,
        [home_of(projected(transit()))]
    );
    assert_eq!(vehicle.kept_home_apps.borrow().len(), 0);
    assert_eq!(vehicle.home_apps.with(Clone::clone), remembered);

    let mut back = vehicle_remembering(Vec::new(), remembered)?;
    assert_eq!(shown_home_windows(&mut back)?, []);
    assert_eq!(
        back.bounds(&VehiclePart::Cards.tag())?.width,
        WIDE.content()?.width
    );
    Ok(())
}

#[test]
fn the_remembered_home_app_shows_once_it_offers_home_again() -> TestResult {
    let remembered = remembering(
        vec![projected(gallery_provider()), projected(transit())],
        Some(projected(transit())),
        false,
    );
    let mut vehicle = vehicle_remembering(Vec::new(), remembered)?;
    vehicle.screen.set_offered_homes(vec![gallery_provider()]);
    vehicle.settle()?;
    assert_eq!(
        shown_home_windows(&mut vehicle)?,
        [home_of(projected(gallery_provider()))]
    );

    vehicle
        .screen
        .set_offered_homes(vec![gallery_provider(), transit()]);
    vehicle.settle()?;

    assert_eq!(
        shown_home_windows(&mut vehicle)?,
        [home_of(projected(transit()))]
    );
    Ok(())
}

#[test]
fn a_hidden_home_is_remembered_hidden() -> TestResult {
    let remembered = remembering(vec![projected(transit())], Some(projected(transit())), true);
    let mut vehicle = vehicle_remembering(Vec::new(), remembered)?;

    vehicle.screen.set_offered_homes(vec![transit()]);
    vehicle.settle()?;

    assert_eq!(shown_home_windows(&mut vehicle)?, []);
    change(&mut vehicle, HomeAppsChange::Show)?;
    assert_eq!(
        shown_home_windows(&mut vehicle)?,
        [home_of(projected(transit()))]
    );
    Ok(())
}

#[test]
fn the_card_column_stays_beside_an_ended_home() -> TestResult {
    let mut vehicle = vehicle_listing_gallery()?;
    change(&mut vehicle, HomeAppsChange::Select(activity()))?;

    vehicle.screen.end_activity(gallery_activity())?;
    vehicle.settle()?;

    assert!(vehicle.bounds(&VehiclePart::Cards.tag())?.width < WIDE.content()?.width);
    Ok(())
}
