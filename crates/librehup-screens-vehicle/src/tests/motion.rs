// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_screens_launcher::Part as LauncherPart;
use librehup_screens_taskbar::Part as TaskbarPart;
use librehup_screens_test_support::motion::{assert_glides, distance};
use librehup_shell_model::{PageName, PageNumber, ProviderId, WindowError, WindowRequest};

use super::hosted_windows::{open_podcasts, page, requested_page, vehicle_on_gallery_home};
use super::{MOTION, SETTINGS, TestResult, Vehicle, WIDE};
use crate::{ShellApp, VehiclePart};

impl Vehicle {
    fn request(&mut self, requests: Vec<WindowRequest<ProviderId>>) {
        let failures = self.screen.apply_window_requests(requests);
        assert_eq!(failures, Vec::<WindowError<ShellApp>>::new());
    }
}

const ROUNDING: f64 = 1e-6;

fn opened_page(number: i64) -> WindowRequest<ProviderId> {
    WindowRequest::OpenPage {
        from: requested_page(number - 1),
        name: PageName::new("episode"),
        page: PageNumber::new(number),
    }
}

fn window_tag(number: i64) -> String {
    page(number).to_string()
}

#[test]
fn an_app_tapped_in_the_launcher_grows_out_of_its_disc_and_rests_over_the_whole_screen()
-> TestResult {
    let mut opened = Vehicle::at_home()?;
    opened.open_settings()?;
    let resting = opened.bounds(&VehiclePart::Surface.tag())?;
    let mut vehicle = Vehicle::at_home()?;
    vehicle.open_launcher()?;
    let entry = vehicle.bounds(&vehicle.app_tag(SETTINGS)?)?;

    vehicle.shown.tap(&vehicle.app_tag(SETTINGS)?)?;
    let path = vehicle.shown.follow(&VehiclePart::Surface.tag(), MOTION)?;

    let start = path[0];
    assert!(super::contains(entry, start), "{start:?} outside {entry:?}");
    assert!(start.width < entry.height, "{start:?}");
    assert_glides(&path, start, resting, "settings window");
    assert!(!vehicle.composes(&LauncherPart::Card.tag()));
    Ok(())
}

#[test]
fn a_page_opened_over_another_slides_in_from_the_side_while_the_page_behind_sinks() -> TestResult {
    let mut vehicle = vehicle_on_gallery_home(WIDE)?;
    open_podcasts(&mut vehicle)?;
    let whole = vehicle.bounds(&window_tag(1))?;

    vehicle.request(vec![opened_page(2)]);
    let entering = vehicle.shown.after_frames(&window_tag(2), 1)?;
    let mut path = vec![vehicle.shown.after_frames(&window_tag(2), 1)?];
    let sinking = vehicle.bounds(&window_tag(1))?;
    path.extend(vehicle.shown.follow(&window_tag(2), MOTION)?);

    assert!(
        entering.x > whole.x && entering.y == whole.y,
        "{entering:?}"
    );
    assert_glides(&path, entering, whole, "page in front");
    assert!(
        sinking.width < whole.width && sinking.height < whole.height,
        "{sinking:?}"
    );
    let (sunk, centre) = (sinking.center(), whole.center());
    assert!((sunk.x - centre.x).get().abs() < ROUNDING, "{sinking:?}");
    assert!((sunk.y - centre.y).get().abs() < ROUNDING, "{sinking:?}");
    assert!(!vehicle.composes(&window_tag(1)));
    Ok(())
}

#[test]
fn closing_the_page_in_front_lets_the_page_behind_rise_back_to_its_whole_place() -> TestResult {
    let mut vehicle = vehicle_on_gallery_home(WIDE)?;
    open_podcasts(&mut vehicle)?;
    let whole = vehicle.bounds(&window_tag(1))?;
    vehicle.request(vec![opened_page(2)]);
    vehicle.shown.come_to_rest(MOTION)?;

    vehicle.shown.tap(&TaskbarPart::Back.tag())?;
    let rising = vehicle.shown.after_frames(&window_tag(1), 1)?;
    let path = vehicle.shown.follow(&window_tag(1), MOTION)?;

    assert!(rising.width < whole.width, "{rising:?}");
    assert_glides(&path, rising, whole, "page behind");
    assert!(!vehicle.composes(&window_tag(2)));
    Ok(())
}

#[test]
fn a_page_closed_while_it_slides_in_turns_back_without_the_page_behind_jumping() -> TestResult {
    let mut vehicle = vehicle_on_gallery_home(WIDE)?;
    open_podcasts(&mut vehicle)?;
    let whole = vehicle.bounds(&window_tag(1))?;
    vehicle.request(vec![opened_page(2)]);
    let before = vehicle.shown.after_frames(&window_tag(1), 4)?;
    let sunk_by = vehicle.shown.after_frames(&window_tag(1), 1)?;
    let per_frame = distance(before, sunk_by);

    vehicle.request(vec![WindowRequest::Close(requested_page(2))]);
    let turned = vehicle.shown.after_frames(&window_tag(1), 1)?;
    let path = vehicle.shown.follow(&window_tag(1), MOTION)?;

    assert!(
        distance(sunk_by, turned) <= per_frame * 1.5,
        "{sunk_by:?} to {turned:?}"
    );
    assert_ne!(turned, whole);
    assert_eq!(path.last(), Some(&whole));
    assert!(!vehicle.composes(&window_tag(2)));
    Ok(())
}
