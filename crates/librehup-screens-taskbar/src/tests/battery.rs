// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::{
    Brush, Color, ColorScheme, DrawCommand, FeatureTag, FontFeature, Icon, Point, Segment,
};
use lavashell_lucide as lucide;
use librehup_settings_core::{BatteryPower, BatteryReading, DeviceStatus, Side, TaskbarEdge};

use super::{PLACEMENTS, Shown, TestError, TestResult, battery_at, taskbar};
use crate::part::Part;
use crate::{BackButton, TaskbarState};

const BOTTOM: (TaskbarEdge, Side) = (TaskbarEdge::Bottom, Side::Left);

fn battery_icons() -> Result<[&'static Icon; 5], TestError> {
    Ok([
        lucide::BATTERY.icon()?,
        lucide::BATTERY_LOW.icon()?,
        lucide::BATTERY_MEDIUM.icon()?,
        lucide::BATTERY_FULL.icon()?,
        lucide::BATTERY_CHARGING.icon()?,
    ])
}

fn charged(battery: Option<BatteryReading>) -> Result<Shown, TestError> {
    charged_in(BOTTOM, battery, ColorScheme::Light)
}

fn charged_in(
    placement: (TaskbarEdge, Side),
    battery: Option<BatteryReading>,
    scheme: ColorScheme,
) -> Result<Shown, TestError> {
    let state = taskbar(None, BackButton::Hidden)?;
    let device = DeviceStatus {
        signal: None,
        mobile_network: None,
        battery,
    };
    Shown::in_scheme(placement, TaskbarState { device, ..state }, scheme)
}

fn drawn_percent(shown: &Shown, expected: &str) -> Option<(Color, Vec<FontFeature>)> {
    shown
        .screen
        .commands()
        .into_iter()
        .find_map(|command| match command {
            DrawCommand::Text { text, style, .. } if text == expected => {
                Some((style.color, style.features.to_vec()))
            }
            _ => None,
        })
}

fn battery_icon_colors(shown: &Shown) -> Result<Vec<Color>, TestError> {
    let outlines: Vec<_> = (battery_icons()?.into_iter())
        .flat_map(|icon| icon.paths)
        .map(|path| (path.start, path.segments.to_vec()))
        .collect();
    let colors = (shown.screen.commands().into_iter())
        .filter_map(|command| match command {
            DrawCommand::Path {
                start,
                segments,
                brush: Brush::Solid(color),
                ..
            } if outlines.contains(&(start, segments.to_vec())) => Some(color),
            _ => None,
        })
        .collect();
    Ok(colors)
}

fn drawn_battery_paths(shown: &Shown) -> Result<Vec<(Point, Vec<Segment>)>, TestError> {
    let outlines: Vec<_> = (battery_icons()?.into_iter())
        .flat_map(|icon| icon.paths)
        .map(|path| (path.start, path.segments.to_vec()))
        .collect();
    let drawn = (shown.screen.commands().into_iter())
        .filter_map(|command| match command {
            DrawCommand::Path {
                start, segments, ..
            } => Some((start, segments.to_vec())),
            _ => None,
        })
        .filter(|path| outlines.contains(path))
        .collect();
    Ok(drawn)
}

fn outline_of(icon: &Icon) -> Vec<(Point, Vec<Segment>)> {
    (icon.paths.iter())
        .map(|path| (path.start, path.segments.to_vec()))
        .collect()
}

fn name_of_battery(shown: &Shown) -> Result<Option<String>, TestError> {
    let battery = shown.bounds(Part::Battery)?;
    let nodes = shown.screen.view().accessibility().nodes.values();
    Ok((nodes.filter(|node| node.bounds == battery)).find_map(|node| node.name.clone()))
}

#[test]
fn the_battery_shows_the_lucide_battery_whose_bars_are_nearest_its_charge() -> TestResult {
    let [empty, low, medium, full, _] = battery_icons()?;
    let charges = [
        (0, empty),
        (15, empty),
        (20, low),
        (45, low),
        (55, medium),
        (80, medium),
        (90, full),
        (100, full),
    ];
    for (percent, icon) in charges {
        let shown = charged(battery_at(percent, BatteryPower::OnBattery))?;
        assert_eq!(
            drawn_battery_paths(&shown)?,
            outline_of(icon),
            "battery at {percent}%"
        );
    }
    Ok(())
}

#[test]
fn a_plugged_in_battery_shows_the_charging_battery_at_any_charge() -> TestResult {
    let charging = battery_icons()?[4];
    for percent in [0, 42, 100] {
        let shown = charged(battery_at(percent, BatteryPower::PluggedIn))?;
        assert_eq!(
            drawn_battery_paths(&shown)?,
            outline_of(charging),
            "battery at {percent}%"
        );
    }
    Ok(())
}

#[test]
fn the_battery_is_named_by_its_charge_inside_the_status() -> TestResult {
    let shown = charged(battery_at(42, BatteryPower::OnBattery))?;
    let battery = shown.bounds(Part::Battery)?;
    let status = shown.bounds(Part::Status)?;
    assert!(
        librehup_screens_test_support::encloses(status, battery),
        "{battery:?} {status:?}"
    );
    assert_eq!(name_of_battery(&shown)?.as_deref(), Some("Battery 42%"));
    Ok(())
}

#[test]
fn a_plugged_in_battery_is_named_plugged_in() -> TestResult {
    let shown = charged(battery_at(42, BatteryPower::PluggedIn))?;
    assert_eq!(
        name_of_battery(&shown)?.as_deref(),
        Some("Battery 42%, charging")
    );
    Ok(())
}

#[test]
fn an_unknown_charge_shows_no_battery() -> TestResult {
    let shown = charged(None)?;
    assert!(!shown.composes(Part::Battery));
    assert!(!shown.composes(Part::BatteryPercent));
    assert_eq!(drawn_battery_paths(&shown)?, Vec::new());
    Ok(())
}

#[test]
fn the_battery_shows_percentage_inside_status_on_every_edge() -> TestResult {
    for placement in PLACEMENTS {
        let shown = charged_in(
            placement,
            battery_at(83, BatteryPower::PluggedIn),
            ColorScheme::Dark,
        )?;
        let island = shown.bounds(Part::Island)?;
        let status = shown.bounds(Part::Status)?;
        let battery = shown.bounds(Part::Battery)?;
        let percent = shown.bounds(Part::BatteryPercent)?;
        assert!(
            librehup_screens_test_support::encloses(island, status),
            "{placement:?} {status:?} {island:?}"
        );
        assert!(
            librehup_screens_test_support::encloses(status, battery),
            "{placement:?} {battery:?} {status:?}"
        );
        assert!(
            librehup_screens_test_support::encloses(battery, percent),
            "{placement:?} {percent:?} {battery:?}"
        );
        let tabular = vec![FontFeature::on(FeatureTag::TABULAR_FIGURES)];
        assert_eq!(
            drawn_percent(&shown, "83%"),
            Some((shown.theme.colors.status_charging, tabular)),
            "{placement:?}"
        );
        match placement.0 {
            TaskbarEdge::Bottom => assert!(percent.x > battery.x, "{placement:?}"),
            TaskbarEdge::Side => assert!(percent.y > battery.y, "{placement:?}"),
        }
    }
    Ok(())
}

#[test]
fn full_battery_percentage_fits_inside_status_on_every_edge() -> TestResult {
    let tabular = vec![FontFeature::on(FeatureTag::TABULAR_FIGURES)];
    for placement in PLACEMENTS {
        let shown = charged_in(
            placement,
            battery_at(100, BatteryPower::OnBattery),
            ColorScheme::Dark,
        )?;
        let island = shown.bounds(Part::Island)?;
        let status = shown.bounds(Part::Status)?;
        let battery = shown.bounds(Part::Battery)?;
        let percent = shown.bounds(Part::BatteryPercent)?;
        assert!(
            librehup_screens_test_support::encloses(island, status),
            "{placement:?} {status:?} {island:?}"
        );
        assert!(
            librehup_screens_test_support::encloses(status, battery),
            "{placement:?} {battery:?} {status:?}"
        );
        assert!(
            librehup_screens_test_support::encloses(battery, percent),
            "{placement:?} {percent:?} {battery:?}"
        );
        assert_eq!(
            drawn_percent(&shown, "100%"),
            Some((shown.theme.colors.on_surface_variant, tabular.clone())),
            "{placement:?}"
        );
        match placement.0 {
            TaskbarEdge::Bottom => assert!(percent.x > battery.x, "{placement:?}"),
            TaskbarEdge::Side => assert!(percent.y > battery.y, "{placement:?}"),
        }
    }
    Ok(())
}

#[test]
fn the_battery_uses_semantic_status_tints_in_dark_and_light_schemes() -> TestResult {
    let tabular = vec![FontFeature::on(FeatureTag::TABULAR_FIGURES)];
    for scheme in [ColorScheme::Dark, ColorScheme::Light] {
        let normal = charged_in(BOTTOM, battery_at(47, BatteryPower::OnBattery), scheme)?;
        assert_eq!(
            drawn_percent(&normal, "47%"),
            Some((normal.theme.colors.on_surface_variant, tabular.clone()))
        );
        assert!(
            battery_icon_colors(&normal)?
                .iter()
                .all(|&color| color == normal.theme.colors.on_surface_variant)
        );

        let low = charged_in(BOTTOM, battery_at(15, BatteryPower::OnBattery), scheme)?;
        assert_eq!(
            drawn_percent(&low, "15%"),
            Some((low.theme.colors.status_low, tabular.clone()))
        );
        assert!(
            battery_icon_colors(&low)?
                .iter()
                .all(|&color| color == low.theme.colors.status_low)
        );

        let charging_low = charged_in(BOTTOM, battery_at(12, BatteryPower::PluggedIn), scheme)?;
        assert_eq!(
            drawn_percent(&charging_low, "12%"),
            Some((charging_low.theme.colors.status_charging, tabular.clone()))
        );
        assert!(
            battery_icon_colors(&charging_low)?
                .iter()
                .all(|&color| color == charging_low.theme.colors.status_charging)
        );
    }
    Ok(())
}
