// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use librehup_screens_test_support::encloses;
use librehup_templated_apps::{Alert, AlertId, RowId, TemplatedAppInteraction, Toast, ToastLength};

use super::fixtures::{action, action_id, list_of, rows};
use super::{Shown, TestResult, VEHICLE, bottom, right};
use crate::Part;

fn speed_camera() -> Alert {
    Alert {
        id: AlertId::new(7),
        title: "Speed camera in 400 m".to_owned(),
        subtitle: Some("Limit 50 km/h".to_owned()),
        icon: None,
        actions: vec![action(60, "Report")],
        duration: Some(Duration::from_secs(10)),
    }
}

#[test]
fn an_alert_shows_over_the_screen_and_its_buttons_tell_the_app() -> TestResult {
    let mut shown = Shown::of(list_of(rows(3)))?;
    assert!(!shown.shows(&Part::Alert));
    shown.change_app(|app| app.alert = Some(speed_camera()))?;
    let alert = shown.bounds(&Part::Alert)?;
    let middle = alert.x + alert.width / 2.0;
    assert!(
        (middle - VEHICLE.width / 2.0).get().abs() < 1.0,
        "{alert:?}"
    );
    assert!(alert.y < VEHICLE.height / 4.0, "{alert:?}");
    assert!(shown.shows_text("Speed camera in 400 m") && shown.shows_text("Limit 50 km/h"));
    shown.tap(&Part::Action(action_id(60)))?;
    shown.tap(&Part::AlertDismiss)?;
    assert_eq!(
        shown.take_sent(),
        [
            TemplatedAppInteraction::TapAction(action_id(60)),
            TemplatedAppInteraction::DismissAlert(AlertId::new(7)),
        ]
    );
    Ok(())
}

#[test]
fn the_screen_under_an_alert_still_takes_taps() -> TestResult {
    let mut shown = Shown::of(list_of(rows(3)))?;
    shown.change_app(|app| app.alert = Some(speed_camera()))?;
    let row = shown.bounds(&Part::Row(RowId::new(2)))?;
    let alert = shown.bounds(&Part::Alert)?;
    assert!(row.y > bottom(alert) || bottom(row) < alert.y || right(row) < alert.x);
    shown.change_app(|app| {
        if let Some(librehup_templated_apps::Template::List(list)) =
            app.screen.as_mut().map(|screen| &mut screen.template)
            && let librehup_templated_apps::Loadable::Loaded(
                librehup_templated_apps::ListContent::Single(items),
            ) = &mut list.content
        {
            items
                .items
                .iter_mut()
                .for_each(|row| row.tap = librehup_templated_apps::RowTap::Opens);
        }
    })?;
    shown.tap(&Part::Row(RowId::new(2)))?;
    assert_eq!(
        shown.take_sent(),
        [TemplatedAppInteraction::SelectRow(RowId::new(2))]
    );
    Ok(())
}

#[test]
fn a_toast_shows_at_the_bottom_in_the_middle() -> TestResult {
    let mut shown = Shown::of(list_of(rows(3)))?;
    let toast = Toast {
        text: "Route saved".to_owned(),
        length: ToastLength::Short,
    };
    shown.change_app(|app| app.toast = Some(toast))?;
    let pill = shown.bounds(&Part::Toast)?;
    let middle = pill.x + pill.width / 2.0;
    assert!((middle - VEHICLE.width / 2.0).get().abs() < 1.0, "{pill:?}");
    assert!(bottom(pill) > VEHICLE.height * 0.8, "{pill:?}");
    assert!(shown.shows_text("Route saved"));
    Ok(())
}

#[test]
fn an_alert_that_ends_by_itself_shows_the_time_it_has_left() -> TestResult {
    let mut shown = Shown::of(list_of(rows(3)))?;
    shown.change_app(|app| app.alert = Some(speed_camera()))?;
    let (alert, timeout) = (
        shown.bounds(&Part::Alert)?,
        shown.bounds(&Part::AlertTimeout)?,
    );
    assert!(encloses(alert, timeout), "{timeout:?} {alert:?}");
    let lasting = Alert {
        duration: None,
        ..speed_camera()
    };
    shown.change_app(|app| app.alert = Some(lasting))?;
    assert!(shown.shows(&Part::Alert) && !shown.shows(&Part::AlertTimeout));
    Ok(())
}
