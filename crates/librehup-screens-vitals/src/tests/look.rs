// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use lavashell_core::prelude::{Density, MotionPreference, Viewport};
use librehup_screens_theme::PartLook;
use librehup_vehicle_apps::DriverSide;
use librehup_vehicle_data::{Daylight, SensorValues};

use super::{Shown, TestError, TestResult, WIDE, cruising};
use crate::part::Part;

fn framed() -> Result<Shown, TestError> {
    Shown::framed(
        (Viewport::new(WIDE, Density::ONE), DriverSide::Left),
        MotionPreference::Reduced,
    )
}

impl Shown {
    fn page_look(&self) -> Option<PartLook> {
        self.page.as_ref().map(|page| page.look())
    }

    fn switch_view(&mut self) -> TestResult {
        self.screen.tap(&Part::ViewSwitch.tag())?;
        Ok(self.screen.settle(Duration::ZERO)?)
    }
}

#[test]
fn the_cluster_view_stays_night() -> TestResult {
    let mut shown = framed()?;
    shown.publish(cruising()?)?;

    assert!(shown.shows(Part::Cluster));
    assert_eq!(shown.page_look(), Some(PartLook::Night));
    Ok(())
}

#[test]
fn the_gauge_view_follows_the_look_of_the_vehicle_screen() -> TestResult {
    let mut shown = framed()?;
    shown.publish(cruising()?)?;
    shown.switch_view()?;

    assert!(shown.shows(Part::Panel));
    assert_eq!(shown.page_look(), Some(PartLook::Vehicle));

    shown.switch_view()?;
    assert!(shown.shows(Part::Cluster));
    assert_eq!(shown.page_look(), Some(PartLook::Night));
    Ok(())
}

#[test]
fn the_empty_page_follows_the_look_of_the_vehicle_screen() -> TestResult {
    let shown = framed()?;

    assert!(shown.shows(Part::Empty));
    assert_eq!(shown.page_look(), Some(PartLook::Vehicle));
    Ok(())
}

#[test]
fn a_night_mode_reading_alone_keeps_the_empty_page_in_the_look_of_the_vehicle_screen() -> TestResult
{
    let mut shown = framed()?;
    shown.publish(vec![SensorValues::NightMode(Daylight::Day)])?;

    assert!(shown.shows(Part::Empty));
    assert!(!shown.shows(Part::Cluster));
    assert_eq!(shown.page_look(), Some(PartLook::Vehicle));
    Ok(())
}
