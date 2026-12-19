// SPDX-License-Identifier: GPL-3.0-only
use std::rc::Rc;

use lavashell_core::prelude::{Dp, Size, Ui};
use librehup_projection_api::{PixelInsets, PixelSize};
use librehup_screens_launcher::Part as LauncherPart;
use librehup_screens_settings::{ChoiceOption, Part as SettingsPart};
use librehup_screens_taskbar::Part as TaskbarPart;
use librehup_screens_theme::VehicleTheme;
use librehup_screens_vehicle_home::{CardContents, FixedCardContent, FixedFrame, ShownContent};
use librehup_settings_core::{
    ClockFormat, DisplayChoice, DisplaySettings, DriverSide, HourCycle, SettingsChange, Side,
    TaskbarEdge,
};

use super::{SCREENS, SETTINGS, TestResult, Vehicle, Video, WIDE, card, contains, theme};
use crate::VehiclePart;

fn side() -> String {
    SettingsPart::Option(ChoiceOption::Display(DisplayChoice::TaskbarEdge(
        TaskbarEdge::Side,
    )))
    .tag()
}
fn bottom() -> String {
    SettingsPart::Option(ChoiceOption::Display(DisplayChoice::TaskbarEdge(
        TaskbarEdge::Bottom,
    )))
    .tag()
}
fn right_hand() -> String {
    SettingsPart::Option(ChoiceOption::Display(DisplayChoice::DriverSide(
        DriverSide::Right,
    )))
    .tag()
}
fn twelve_hour() -> String {
    SettingsPart::Option(ChoiceOption::Display(DisplayChoice::ClockFormat(
        ClockFormat::TwelveHour,
    )))
    .tag()
}

const PLACEMENTS: [(TaskbarEdge, DriverSide, Option<Side>, Side); 6] = [
    (
        TaskbarEdge::Bottom,
        DriverSide::Automatic,
        Some(Side::Right),
        Side::Right,
    ),
    (
        TaskbarEdge::Bottom,
        DriverSide::Left,
        Some(Side::Right),
        Side::Left,
    ),
    (TaskbarEdge::Bottom, DriverSide::Right, None, Side::Right),
    (TaskbarEdge::Side, DriverSide::Automatic, None, Side::Left),
    (TaskbarEdge::Side, DriverSide::Left, None, Side::Left),
    (
        TaskbarEdge::Side,
        DriverSide::Right,
        Some(Side::Left),
        Side::Right,
    ),
];

fn placed(edge: TaskbarEdge, driver_side: DriverSide) -> DisplaySettings {
    DisplaySettings::default()
        .with(DisplayChoice::TaskbarEdge(edge))
        .with(DisplayChoice::DriverSide(driver_side))
}

#[test]
fn the_display_settings_place_the_taskbar_and_the_cards_beside_it() -> TestResult {
    for (edge, driver_side, reported, sitting) in PLACEMENTS {
        let mut vehicle = Vehicle::new(WIDE, placed(edge, driver_side))?;
        vehicle.screen.set_reported_driver_side(reported);
        vehicle.settle()?;
        let taskbar = vehicle.bounds(&VehiclePart::Taskbar.tag())?;
        let cards = vehicle.bounds(&VehiclePart::Cards.tag())?;
        let frame = vehicle.bounds(&card().to_string())?;
        let placement = (edge, driver_side, reported);

        assert!(contains(cards, frame), "{placement:?}");
        assert_eq!(cards.intersection(taskbar), None, "{placement:?}");
        match (edge, sitting) {
            (TaskbarEdge::Bottom, _) => assert!(taskbar.y > cards.y, "{placement:?}"),
            (TaskbarEdge::Side, Side::Left) => assert!(taskbar.x < cards.x, "{placement:?}"),
            (TaskbarEdge::Side, Side::Right) => assert!(taskbar.x > cards.x, "{placement:?}"),
        }
        let (left, right) = (
            frame.x - cards.x,
            cards.x + cards.width - frame.x - frame.width,
        );
        match sitting {
            Side::Left => assert!(left < right, "{placement:?}"),
            Side::Right => assert!(right < left, "{placement:?}"),
        }
    }
    Ok(())
}

struct EmptyFixedContent;

impl FixedCardContent for EmptyFixedContent {
    fn compose(&self, _: &mut Ui, _: &VehicleTheme, _: &FixedFrame) {}
}

#[test]
fn the_vehicle_home_draws_a_fixed_card_at_its_size_and_the_page_spacing_on_the_driver_side()
-> TestResult {
    let page = theme().spacing.page;
    let hosted = ShownContent::Fixed {
        requested: Some(Size::new(Dp::new(2000.0), Dp::new(2000.0))),
        content: Rc::new(EmptyFixedContent),
    };
    for (edge, driver_side, reported, sitting) in PLACEMENTS {
        for video in SCREENS {
            let mut vehicle = Vehicle::new(video, placed(edge, driver_side))?;
            vehicle.screen.set_reported_driver_side(reported);
            vehicle
                .screen
                .set_card_contents(CardContents::from_iter([(card(), hosted.clone())]));
            vehicle.settle()?;
            let cards = vehicle.bounds(&VehiclePart::Cards.tag())?;
            let drawn = vehicle.bounds(&card().to_string())?;
            let shown = (edge, driver_side, reported, video);
            let frames = vehicle.screen.card_frames();
            let Some((_, fixed)) = frames.fixed().find(|(id, _)| **id == card()) else {
                panic!("the frame of {} is not fixed: {shown:?}", card());
            };

            let density = vehicle.screen.viewport().density;
            let pixels = |length: Dp| density.to_px(length).get();
            assert_eq!(drawn.size(), fixed.size, "{shown:?}");
            assert_eq!(
                pixels(drawn.width),
                f64::from(fixed.pixels.width),
                "{shown:?}"
            );
            assert_eq!(
                pixels(drawn.height),
                f64::from(fixed.pixels.height),
                "{shown:?}"
            );
            let beside = match sitting {
                Side::Left => drawn.x - cards.x,
                Side::Right => cards.x + cards.width - drawn.x - drawn.width,
            };
            assert_eq!(drawn.y - cards.y, page, "{shown:?}");
            assert_eq!(beside, page, "{shown:?}");
        }
    }
    Ok(())
}

#[test]
fn the_launcher_starts_its_apps_at_the_driver_side_clear_of_the_taskbar() -> TestResult {
    for (edge, driver_side, reported, sitting) in PLACEMENTS {
        let mut vehicle = Vehicle::new(WIDE, placed(edge, driver_side))?;
        vehicle.screen.set_reported_driver_side(reported);
        vehicle.tap(&TaskbarPart::Launcher.tag())?;
        let card = vehicle.bounds(&LauncherPart::Card.tag())?;
        let app = vehicle.bounds(&vehicle.app_tag(SETTINGS)?)?;
        let placement = (edge, driver_side, reported);

        let island = vehicle.bounds(&TaskbarPart::Island.tag())?;
        assert_eq!(card.intersection(island), None, "{placement:?}");
        assert!(contains(card, app), "{placement:?}");
        let (left, right) = (app.x - card.x, card.x + card.width - app.x - app.width);
        match sitting {
            Side::Left => assert!(left < right, "{placement:?}"),
            Side::Right => assert!(right < left, "{placement:?}"),
        }
    }
    Ok(())
}

#[test]
fn the_screen_lays_out_in_the_content_area_of_the_vehicle() -> TestResult {
    let inset = PixelInsets {
        top: 24,
        right: 0,
        bottom: 12,
        left: 36,
    };
    let screens = SCREENS.map(|screen| Video {
        content_insets: inset,
        ..screen
    });
    let stretched = [1.25, 0.8].map(|pixel_aspect_ratio| Video {
        pixel_aspect_ratio,
        ..screens[0]
    });
    let smaller = Video {
        frame: PixelSize {
            width: 1280,
            height: 720,
        },
        shown: super::PixelRect {
            left: 0,
            top: 0,
            width: 1280,
            height: 720,
        },
        dpi: 160,
        ..screens[0]
    };
    let mut vehicle = Vehicle::at_home()?;
    vehicle.open_settings()?;
    for video in screens.into_iter().chain(stretched).chain([smaller]) {
        vehicle.show_video(video)?;
        let content = video.content()?;

        let parts = [
            (
                VehiclePart::Taskbar.tag().to_owned(),
                vehicle.bounds(&VehiclePart::Taskbar.tag())?,
            ),
            (
                TaskbarPart::Island.tag(),
                vehicle.bounds(&TaskbarPart::Island.tag())?,
            ),
            (
                SettingsPart::Tabs.tag(),
                vehicle.bounds(&SettingsPart::Tabs.tag())?,
            ),
        ];
        for (part, bounds) in parts {
            assert!(contains(content, bounds), "{part} in {video:?}");
        }
    }
    Ok(())
}

#[test]
fn the_settings_page_keeps_clear_of_the_taskbar_on_every_edge() -> TestResult {
    for (edge, driver_side) in [
        (TaskbarEdge::Bottom, DriverSide::Left),
        (TaskbarEdge::Side, DriverSide::Left),
        (TaskbarEdge::Side, DriverSide::Right),
    ] {
        let mut vehicle = Vehicle::new(WIDE, placed(edge, driver_side))?;
        vehicle.open_settings()?;
        let taskbar = vehicle.bounds(&VehiclePart::Taskbar.tag())?;
        let tabs = vehicle.bounds(&SettingsPart::Tabs.tag())?;
        let rows = vehicle.bounds(&SettingsPart::Rows.tag())?;

        assert_eq!(tabs.intersection(taskbar), None, "{edge:?} {driver_side:?}");
        if edge == TaskbarEdge::Side {
            assert_eq!(rows.intersection(taskbar), None, "{driver_side:?}");
        }
    }
    Ok(())
}

#[test]
fn a_tapped_setting_moves_the_taskbar_and_reaches_every_reader_of_the_settings() -> TestResult {
    let mut vehicle = Vehicle::at_home()?;
    vehicle.open_settings()?;
    let island = |vehicle: &Vehicle| vehicle.bounds(&TaskbarPart::Island.tag());
    let rows = |vehicle: &Vehicle| vehicle.bounds(&SettingsPart::Rows.tag());

    assert!(island(&vehicle)?.y > rows(&vehicle)?.y);
    vehicle.tap(&side())?;
    assert_eq!(
        vehicle.settings.current().display().taskbar_edge(),
        TaskbarEdge::Side
    );
    assert!(island(&vehicle)?.x < rows(&vehicle)?.x);
    vehicle.tap(&right_hand())?;
    assert!(island(&vehicle)?.x > rows(&vehicle)?.x);
    vehicle.tap(&bottom())?;
    assert!(island(&vehicle)?.y > rows(&vehicle)?.y);

    vehicle.tap(&side())?;
    vehicle.tap(&TaskbarPart::Back.tag())?;
    let cards = vehicle.bounds(&VehiclePart::Cards.tag())?;
    assert!(island(&vehicle)?.x > cards.x + cards.width);
    Ok(())
}

#[test]
fn a_change_made_by_another_reader_of_the_settings_moves_the_taskbar() -> TestResult {
    let mut vehicle = Vehicle::at_home()?;

    vehicle.change_settings(SettingsChange::Display(
        DisplayChoice::TaskbarEdge(TaskbarEdge::Side).into(),
    ))?;

    let island = vehicle.bounds(&TaskbarPart::Island.tag())?;
    assert!(island.height > island.width);
    Ok(())
}

#[test]
fn the_side_reported_by_the_vehicle_moves_an_automatic_side_taskbar() -> TestResult {
    let display = placed(TaskbarEdge::Side, DriverSide::Automatic);
    let mut vehicle = Vehicle::new(WIDE, display)?;
    let left = vehicle.bounds(&TaskbarPart::Island.tag())?;

    vehicle.screen.set_reported_driver_side(Some(Side::Right));
    vehicle.settle()?;

    assert!(vehicle.bounds(&TaskbarPart::Island.tag())?.x > left.x);
    Ok(())
}

#[test]
fn a_tapped_clock_format_reaches_the_taskbar() -> TestResult {
    let mut vehicle = Vehicle::at_home()?;
    vehicle.open_settings()?;

    vehicle.tap(&twelve_hour())?;

    let settings = vehicle.screen.inputs.taskbar_settings();
    assert_eq!(settings.hour_cycle, HourCycle::TwelveHour);
    Ok(())
}

#[test]
fn the_hour_cycle_of_the_device_reaches_a_taskbar_with_an_automatic_clock() -> TestResult {
    let display =
        DisplaySettings::default().with(DisplayChoice::ClockFormat(ClockFormat::Automatic));
    let vehicle = Vehicle::new(WIDE, display)?;

    vehicle.screen.set_device_hour_cycle(HourCycle::TwelveHour);

    let settings = vehicle.screen.inputs.taskbar_settings();
    assert_eq!(settings.hour_cycle, HourCycle::TwelveHour);
    Ok(())
}
