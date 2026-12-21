// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::DrawCommand;
use librehup_screens_taskbar::Part as TaskbarPart;

use super::{TestResult, Vehicle};

fn drawn_texts(vehicle: &Vehicle) -> Vec<String> {
    vehicle
        .shown
        .commands()
        .into_iter()
        .filter_map(|command| match command {
            DrawCommand::Text { text, .. } => Some(text),
            _ => None,
        })
        .collect()
}

#[test]
fn reporting_a_vehicle_clock_hides_and_restores_the_taskbar_clock() -> TestResult {
    let mut vehicle = Vehicle::at_home()?;
    assert!(vehicle.composes(&TaskbarPart::Status.tag()));
    assert!(drawn_texts(&vehicle).iter().any(|text| text == "13:05"));

    vehicle.screen.set_reported_vehicle_shows_clock(true);
    vehicle.settle()?;
    assert!(!vehicle.composes(&TaskbarPart::Status.tag()));
    assert!(!drawn_texts(&vehicle).iter().any(|text| text == "13:05"));

    vehicle.screen.set_reported_vehicle_shows_clock(false);
    vehicle.settle()?;
    assert!(vehicle.composes(&TaskbarPart::Status.tag()));
    assert!(drawn_texts(&vehicle).iter().any(|text| text == "13:05"));
    Ok(())
}
