// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::{ColorScheme, Dp, Point, Rect};
use librehup_screens_test_support::{encloses, nearly_equal};
use librehup_shell_model::ActivityName;
use librehup_vehicle_apps::DriverSide;

use super::{ENTRANCE, Listing, Shown, TestError, TestResult};
use crate::metrics::DISC;
use crate::{LaunchableActivities, LaunchableActivity, Part};

fn disc_in_row(shown: &Shown, row: Rect) -> Option<Rect> {
    shown
        .screen
        .fill_bounds_inside(row)
        .into_iter()
        .find(|fill| nearly_equal(fill.width, DISC) && nearly_equal(fill.height, DISC))
}

fn app_places(shown: &Shown) -> Result<Vec<Rect>, TestError> {
    (shown.ids.iter())
        .map(|&(id, _)| shown.bounds(Part::App(id)))
        .collect()
}

fn toward_driver(driver_side: DriverSide, place: Rect, resting: Rect) -> f64 {
    let moved = (place.x - resting.x).get();
    match driver_side {
        DriverSide::Left => -moved,
        DriverSide::Right => moved,
    }
}

#[test]
fn rows_slide_in_from_the_driver_the_nearest_column_first_and_rest_where_they_are_laid_out()
-> TestResult {
    for driver_side in [DriverSide::Left, DriverSide::Right] {
        let resting = app_places(&Shown::new(driver_side)?)?;
        let first = resting[0];
        let Some(rows) = resting.iter().position(|place| place.x != first.x) else {
            panic!("{driver_side:?}: every app lies in one column");
        };
        let mut opening = Shown::opening(Listing::new(driver_side))?;

        opening.screen.frame()?;
        let entering = app_places(&opening)?;
        for (place, rest) in entering.iter().zip(&resting) {
            assert!(
                toward_driver(driver_side, *place, *rest) > 0.0,
                "{driver_side:?}: {place:?} starts at rest {rest:?}"
            );
            assert_eq!(place.y, rest.y, "{driver_side:?}");
        }
        opening.screen.frame()?;
        opening.screen.frame()?;
        let started = app_places(&opening)?;
        assert_ne!(started[0], entering[0], "{driver_side:?}");
        assert_eq!(started[rows], entering[rows], "{driver_side:?}");

        opening.screen.come_to_rest(ENTRANCE)?;
        assert_eq!(app_places(&opening)?, resting, "{driver_side:?}");
    }
    Ok(())
}

#[test]
fn app_discs_move_in_lockstep_with_their_rows_on_the_first_frame_after_scrolling() -> TestResult {
    let activities = LaunchableActivities::new(
        (0..40)
            .map(|index| LaunchableActivity {
                name: ActivityName::new(format!("org.example.app{index}"), "Main"),
                label: format!("Zz {index:03}"),
                icon: None,
            })
            .collect(),
    );
    for driver_side in [DriverSide::Left, DriverSide::Right] {
        let mut shown = Shown::listing(driver_side, ColorScheme::Dark, activities.clone())?;
        let card = shown.bounds(Part::Card)?;
        let resting = app_places(&shown)?;
        let Some(second_column_index) = resting.iter().position(|place| place.x != resting[0].x)
        else {
            panic!("{driver_side:?}: every app lies in one column");
        };
        let (tracked, _) = shown.ids[second_column_index];
        let row_before = shown.bounds(Part::App(tracked))?;
        assert!(
            encloses(card, row_before),
            "{driver_side:?}: {row_before:?}"
        );
        let Some(disc_before) = disc_in_row(&shown, row_before) else {
            panic!("{driver_side:?}: disc missing from resting row {row_before:?}");
        };
        let offset_x = disc_before.x - row_before.x;
        let offset_y = disc_before.y - row_before.y;

        let middle = card.center();
        let drag = Dp::new(80.0);
        let lifted = match driver_side {
            DriverSide::Left => Point::new(middle.x - drag, middle.y),
            DriverSide::Right => Point::new(middle.x + drag, middle.y),
        };
        shown.screen.swipe(middle, lifted)?;
        shown.screen.frame()?;

        let row_after = shown.bounds(Part::App(tracked))?;
        assert!(encloses(card, row_after), "{driver_side:?}: {row_after:?}");
        assert_ne!(
            row_after.x, row_before.x,
            "{driver_side:?}: swipe did not scroll the row"
        );
        let Some(disc_after) = disc_in_row(&shown, row_after) else {
            panic!("{driver_side:?}: disc lagged outside its scrolled row {row_after:?}");
        };
        assert!(
            nearly_equal(disc_after.x - row_after.x, offset_x),
            "{driver_side:?}: disc lagged behind row: before=({row_before:?}, {disc_before:?}) after=({row_after:?}, {disc_after:?})"
        );
        assert!(
            nearly_equal(disc_after.y - row_after.y, offset_y),
            "{driver_side:?}: disc shifted vertically: before=({row_before:?}, {disc_before:?}) after=({row_after:?}, {disc_after:?})"
        );
    }
    Ok(())
}
