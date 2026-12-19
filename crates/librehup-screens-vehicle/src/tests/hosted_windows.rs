// SPDX-License-Identifier: GPL-3.0-only
use std::rc::Rc;

use lavashell_components::UiExt;
use lavashell_core::numbers::whole_count;
use lavashell_core::prelude::{Dp, Modifier, NumberError, Ui};
use librehup_hosted_windows::WindowRole;
use librehup_projection_api::{PixelRect, ShellKey};
use librehup_screens_taskbar::Part as TaskbarPart;
use librehup_screens_theme::VehicleTheme;
use librehup_screens_vehicle_home::{
    CardContents, FixedCardContent, FixedFrame, ShownContent, WindowContents,
};
use librehup_settings_core::{DisplayChoice, DisplaySettings, DriverSide, TaskbarEdge};
use librehup_shell_insets::PixelCutout;
use librehup_shell_model::{
    CardId, CardName, HomeAppsChange, HostedApp, PageName, PageNumber, ProviderId, Shell,
    ShellWindow, WindowError, WindowRequest,
};

use super::{TestError, TestResult, Vehicle, Video, WIDE, card, hosted_change};
use crate::{HostedWindowFrame, ShellApp, VehiclePart};

const WIDE_DENSITY: f64 = 1.5;

pub(super) fn gallery() -> ProviderId {
    ProviderId::new("org.example.gallery")
}

fn podcasts() -> ProviderId {
    card().provider().clone()
}

pub(super) fn requested_page(number: i64) -> ShellWindow<ProviderId> {
    ShellWindow::Page {
        app: podcasts(),
        page: PageNumber::new(number),
    }
}

pub(super) fn page(number: i64) -> ShellWindow<HostedApp> {
    requested_page(number).map_app(HostedApp::Projected)
}

fn home() -> ShellWindow<HostedApp> {
    ShellWindow::Home(HostedApp::Projected(gallery()))
}

pub(super) struct TaggedWindow(pub(super) String);

impl FixedCardContent for TaggedWindow {
    fn compose(&self, ui: &mut Ui, _: &VehicleTheme, _: &FixedFrame) {
        ui.space(Modifier::new().tag(self.0.clone()));
    }
}

pub(super) fn drawn(window: &ShellWindow<HostedApp>) -> String {
    format!("drawn {window}")
}

pub(super) fn bottom_bar_on_the_left() -> DisplaySettings {
    DisplaySettings::default()
        .with(DisplayChoice::TaskbarEdge(TaskbarEdge::Bottom))
        .with(DisplayChoice::DriverSide(DriverSide::Left))
}

pub(super) fn vehicle_on_gallery_home(video: Video) -> Result<Vehicle, TestError> {
    let mut vehicle = Vehicle::new(video, bottom_bar_on_the_left())?;
    vehicle.screen.set_offered_homes(vec![gallery()]);
    vehicle
        .home_apps
        .change(hosted_change(HomeAppsChange::Add(HostedApp::Projected(
            gallery(),
        ))));
    let contents = [home(), page(1), page(2)].map(|window| {
        let content: Rc<dyn FixedCardContent> = Rc::new(TaggedWindow(drawn(&window)));
        (window, content)
    });
    vehicle
        .screen
        .set_window_contents(WindowContents::from_iter(contents));
    vehicle.settle()?;
    Ok(vehicle)
}

fn apply(vehicle: &mut Vehicle, requests: Vec<WindowRequest<ProviderId>>) -> TestResult {
    let failures = vehicle.screen.apply_window_requests(requests);
    assert_eq!(failures, Vec::<WindowError<ShellApp>>::new());
    vehicle.settle()
}

pub(super) fn open_podcasts(vehicle: &mut Vehicle) -> TestResult {
    apply(
        vehicle,
        vec![WindowRequest::OpenApp {
            app: podcasts(),
            first_page: PageNumber::new(1),
        }],
    )
}

pub(super) fn frame_of(
    vehicle: &mut Vehicle,
    window: &ShellWindow<HostedApp>,
) -> Result<HostedWindowFrame, TestError> {
    let frames = vehicle.window_frames.frames_in(vehicle.shown.view())?;
    let found = frames.into_iter().find(|frame| frame.window == *window);
    found.ok_or_else(|| TestError::NotListed(window.to_string()))
}

pub(super) fn wide_pixels(length: Dp) -> f64 {
    (length.get() * WIDE_DENSITY).round()
}

fn wide_pixel_at(length: Dp) -> Result<u32, TestError> {
    let pixel = whole_count(wide_pixels(length))?;
    Ok(u32::try_from(pixel).map_err(|_too_large| NumberError::OutOfRange)?)
}

pub(super) fn later_card() -> CardId {
    CardId::new(podcasts(), CardName::new("later"))
}

pub(super) fn show_a_fixed_card_after_one_without_contents(vehicle: &mut Vehicle) -> TestResult {
    let mut shell = Shell::new();
    shell.register_card(card(), 0, true)?;
    shell.register_card(later_card(), 1, true)?;
    vehicle.screen.set_shell(shell);
    let later = ShellWindow::Card(later_card());
    let content: Rc<dyn FixedCardContent> = Rc::new(TaggedWindow(drawn(&later)));
    let fixed = ShownContent::Fixed {
        requested: None,
        content,
    };
    (vehicle.screen).set_card_contents(CardContents::from_iter([(later_card(), fixed)]));
    vehicle.settle()
}

pub(super) fn taskbar_height(vehicle: &Vehicle) -> Result<f64, TestError> {
    Ok(wide_pixels(
        vehicle.bounds(&VehiclePart::Taskbar.tag())?.height,
    ))
}

#[test]
fn a_home_app_draws_its_window_under_the_cards_which_move_to_the_passenger_column() -> TestResult {
    let mut vehicle = vehicle_on_gallery_home(WIDE)?;

    assert!(vehicle.composes(&drawn(&home())));
    let cards = vehicle.bounds(&VehiclePart::Cards.tag())?;
    let content = WIDE.content()?;
    let column = (content.width * 0.36)
        .max(Dp::new(300.0))
        .min(Dp::new(340.0));
    assert_eq!(cards.width, column);
    assert_eq!(cards.x + cards.width, content.x + content.width);
    let frame = frame_of(&mut vehicle, &home())?;
    assert_eq!(frame.role, WindowRole::Home);
    assert!(frame.shown);
    assert_eq!(
        (frame.frame.pixels.width, frame.frame.pixels.height),
        (WIDE.shown.width, WIDE.shown.height)
    );
    let insets = frame.insets;
    assert_eq!(f64::from(insets.visible.right), wide_pixels(column));
    assert_eq!(f64::from(insets.stable.right), wide_pixels(column));
    assert_eq!(f64::from(insets.visible.bottom), taskbar_height(&vehicle)?);
    assert_eq!(insets.visible.left, 0);
    Ok(())
}

#[test]
fn an_app_window_covers_home_and_the_cards_and_is_inset_only_by_the_taskbar() -> TestResult {
    let mut vehicle = vehicle_on_gallery_home(WIDE)?;

    open_podcasts(&mut vehicle)?;

    assert!(vehicle.composes(&drawn(&page(1))));
    assert!(!vehicle.composes(&drawn(&home())));
    assert!(!vehicle.composes(&VehiclePart::Cards.tag()));
    assert!(vehicle.composes(&TaskbarPart::Back.tag()));
    let app = frame_of(&mut vehicle, &page(1))?;
    assert_eq!(app.role, WindowRole::App(None));
    assert!(app.shown);
    assert_eq!(app.insets.visible.right, 0);
    assert_eq!(
        f64::from(app.insets.visible.bottom),
        taskbar_height(&vehicle)?
    );
    assert!(!frame_of(&mut vehicle, &home())?.shown);
    Ok(())
}

#[test]
fn back_closes_a_page_that_does_not_take_back_and_shows_the_page_behind() -> TestResult {
    let mut vehicle = vehicle_on_gallery_home(WIDE)?;
    open_podcasts(&mut vehicle)?;
    apply(
        &mut vehicle,
        vec![WindowRequest::OpenPage {
            from: requested_page(1),
            name: PageName::new("episode"),
            page: PageNumber::new(2),
        }],
    )?;
    let episode = frame_of(&mut vehicle, &page(2))?;
    assert_eq!(
        episode.role,
        WindowRole::App(Some(PageName::new("episode")))
    );
    assert!(!frame_of(&mut vehicle, &page(1))?.shown);

    vehicle.tap(&TaskbarPart::Back.tag())?;

    assert!(vehicle.composes(&drawn(&page(1))));
    assert!(frame_of(&mut vehicle, &page(2)).is_err());
    assert_eq!(vehicle.backs.take(), []);
    vehicle.tap(&TaskbarPart::Back.tag())?;
    assert!(vehicle.composes(&drawn(&home())));
    assert!(!vehicle.composes(&TaskbarPart::Back.tag()));
    Ok(())
}

#[test]
fn back_goes_to_a_page_that_takes_it_until_the_app_declines() -> TestResult {
    let mut vehicle = vehicle_on_gallery_home(WIDE)?;
    open_podcasts(&mut vehicle)?;
    apply(
        &mut vehicle,
        vec![WindowRequest::HandleBack {
            window: requested_page(1),
            handles: true,
        }],
    )?;

    vehicle.tap(&TaskbarPart::Back.tag())?;

    assert_eq!(vehicle.backs.take(), [page(1)]);
    assert!(vehicle.composes(&drawn(&page(1))));
    apply(
        &mut vehicle,
        vec![WindowRequest::BackDeclined(requested_page(1))],
    )?;
    assert!(vehicle.composes(&drawn(&home())));
    Ok(())
}

#[test]
fn a_pressed_card_that_takes_back_gets_the_back_of_the_home_screen() -> TestResult {
    let mut vehicle = vehicle_on_gallery_home(WIDE)?;
    let pressed = ShellWindow::Card(card());
    apply(
        &mut vehicle,
        vec![WindowRequest::HandleBack {
            window: ShellWindow::Card(card()),
            handles: true,
        }],
    )?;
    assert!(!vehicle.composes(&TaskbarPart::Back.tag()));

    (vehicle.screen.presser())(&pressed)?;
    vehicle.settle()?;
    vehicle.tap(&TaskbarPart::Back.tag())?;

    assert_eq!(vehicle.backs.take(), [pressed]);
    Ok(())
}

#[test]
fn the_back_key_of_the_vehicle_closes_a_page_and_then_the_app_as_the_back_button_does() -> TestResult
{
    let mut vehicle = vehicle_on_gallery_home(WIDE)?;
    open_podcasts(&mut vehicle)?;
    apply(
        &mut vehicle,
        vec![WindowRequest::OpenPage {
            from: requested_page(1),
            name: PageName::new("episode"),
            page: PageNumber::new(2),
        }],
    )?;

    vehicle.screen.press_key(ShellKey::Back);
    vehicle.settle()?;
    assert!(vehicle.composes(&drawn(&page(1))));
    assert!(frame_of(&mut vehicle, &page(2)).is_err());

    vehicle.screen.press_key(ShellKey::Back);
    vehicle.settle()?;
    assert!(vehicle.composes(&drawn(&home())));
    assert_eq!(vehicle.backs.take(), []);
    Ok(())
}

#[test]
fn the_back_key_of_the_vehicle_reaches_a_page_that_takes_back() -> TestResult {
    let mut vehicle = vehicle_on_gallery_home(WIDE)?;
    open_podcasts(&mut vehicle)?;
    apply(
        &mut vehicle,
        vec![WindowRequest::HandleBack {
            window: requested_page(1),
            handles: true,
        }],
    )?;

    vehicle.screen.press_key(ShellKey::Back);
    vehicle.settle()?;

    assert_eq!(vehicle.backs.take(), [page(1)]);
    assert!(vehicle.composes(&drawn(&page(1))));
    Ok(())
}

#[test]
fn the_back_key_of_the_vehicle_does_nothing_on_home() -> TestResult {
    let mut vehicle = vehicle_on_gallery_home(WIDE)?;

    vehicle.screen.press_key(ShellKey::Back);
    vehicle.settle()?;

    assert!(vehicle.composes(&drawn(&home())));
    assert_eq!(vehicle.backs.take(), []);
    Ok(())
}

#[test]
fn a_passthrough_page_shows_home_and_the_cards_frosted_beneath_it() -> TestResult {
    let mut vehicle = vehicle_on_gallery_home(WIDE)?;
    open_podcasts(&mut vehicle)?;
    assert!(!vehicle.composes(&VehiclePart::Frost.tag()));

    apply(
        &mut vehicle,
        vec![WindowRequest::Passthrough {
            window: requested_page(1),
            passthrough: true,
        }],
    )?;

    for window in [home(), page(1)] {
        assert!(vehicle.composes(&drawn(&window)), "{window}");
    }
    for part in [VehiclePart::Cards, VehiclePart::Frost] {
        assert!(vehicle.composes(&part.tag()), "{part:?}");
    }
    assert!(frame_of(&mut vehicle, &home())?.shown);
    Ok(())
}

#[test]
fn the_ui_of_the_vehicle_is_a_cutout_of_each_window_it_overlaps() -> TestResult {
    let button = PixelRect {
        left: 1800,
        top: 120,
        width: 90,
        height: 60,
    };
    let video = Video {
        vehicle_ui: Some(button),
        ..WIDE
    };
    let mut vehicle = vehicle_on_gallery_home(video)?;
    open_podcasts(&mut vehicle)?;

    let app = frame_of(&mut vehicle, &page(1))?;

    let top_in_the_window = button.top - WIDE.shown.top;
    let cutout = PixelCutout {
        left: button.left,
        top: top_in_the_window,
        right: button.left + button.width,
        bottom: top_in_the_window + button.height,
    };
    assert_eq!(app.insets.cutouts, [cutout]);
    assert_eq!(app.insets.stable_cutouts, [cutout]);
    Ok(())
}

#[test]
fn an_ended_app_closes_its_pages_and_home_shows_again() -> TestResult {
    let mut vehicle = vehicle_on_gallery_home(WIDE)?;
    open_podcasts(&mut vehicle)?;

    apply(&mut vehicle, vec![WindowRequest::AppEnded(podcasts())])?;

    assert!(vehicle.composes(&drawn(&home())));
    assert!(frame_of(&mut vehicle, &page(1)).is_err());
    Ok(())
}

#[test]
fn without_a_home_app_the_cards_take_the_room_beside_the_taskbar() -> TestResult {
    let mut vehicle = vehicle_on_gallery_home(WIDE)?;

    (vehicle.home_apps).change(hosted_change(HomeAppsChange::Remove(HostedApp::Projected(
        gallery(),
    ))));
    vehicle.settle()?;

    let cards = vehicle.bounds(&VehiclePart::Cards.tag())?;
    assert_eq!(cards.width, WIDE.content()?.width);
    assert!(frame_of(&mut vehicle, &home()).is_err());
    Ok(())
}

#[test]
fn a_hosted_card_drawn_after_a_card_without_contents_gets_a_window_of_its_drawn_size() -> TestResult
{
    let mut vehicle = vehicle_on_gallery_home(WIDE)?;

    show_a_fixed_card_after_one_without_contents(&mut vehicle)?;

    let drawn = vehicle.bounds(&later_card().to_string())?;
    let later = frame_of(&mut vehicle, &ShellWindow::Card(later_card()))?;
    assert_eq!(later.role, WindowRole::Card(later_card().name().clone()));
    assert!(later.shown);
    assert_eq!(
        (
            f64::from(later.frame.pixels.width),
            f64::from(later.frame.pixels.height)
        ),
        (wide_pixels(drawn.width), wide_pixels(drawn.height))
    );
    Ok(())
}

#[test]
fn the_ui_of_the_vehicle_is_a_cutout_of_a_hosted_card_where_the_card_is_drawn() -> TestResult {
    let mut vehicle = vehicle_on_gallery_home(WIDE)?;
    show_a_fixed_card_after_one_without_contents(&mut vehicle)?;
    let drawn = vehicle.bounds(&later_card().to_string())?;
    let (into_card, width, height) = (6, 30, 20);
    let button = PixelRect {
        left: wide_pixel_at(drawn.x)? + into_card,
        top: wide_pixel_at(drawn.y)? + into_card,
        width,
        height,
    };

    vehicle.show_video(Video {
        vehicle_ui: Some(button),
        ..WIDE
    })?;

    let later = frame_of(&mut vehicle, &ShellWindow::Card(later_card()))?;
    let cutout = PixelCutout {
        left: into_card,
        top: into_card,
        right: into_card + width,
        bottom: into_card + height,
    };
    assert_eq!(later.insets.cutouts, [cutout]);
    Ok(())
}

#[test]
fn a_hosted_card_keeps_the_place_where_it_was_drawn_while_an_app_covers_home() -> TestResult {
    let mut vehicle = vehicle_on_gallery_home(WIDE)?;
    show_a_fixed_card_after_one_without_contents(&mut vehicle)?;
    let later = ShellWindow::Card(later_card());
    let at_home = frame_of(&mut vehicle, &later)?;

    open_podcasts(&mut vehicle)?;

    assert!(!vehicle.composes(&VehiclePart::Cards.tag()));
    let covered = frame_of(&mut vehicle, &later)?;
    assert_eq!(
        covered,
        HostedWindowFrame {
            shown: false,
            ..at_home
        }
    );
    Ok(())
}

#[test]
fn the_now_playing_key_of_the_vehicle_asks_to_open_the_playing_app_and_leaves_the_windows()
-> TestResult {
    let mut vehicle = vehicle_on_gallery_home(WIDE)?;
    open_podcasts(&mut vehicle)?;

    vehicle.screen.press_key(ShellKey::NowPlaying);
    vehicle.settle()?;

    assert_eq!(vehicle.now_playing_opened.get(), 1);
    assert!(vehicle.composes(&drawn(&page(1))));
    assert_eq!(vehicle.backs.take(), []);
    Ok(())
}
