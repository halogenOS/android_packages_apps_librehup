// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::{DrawCommand, Icon, Point, Segment};
use lavashell_lucide as lucide;
use librehup_settings_core::{
    BatteryPower, DeviceStatus, MobileNetwork, Side, SignalBars, TaskbarEdge,
};

use super::{PLACEMENTS, Shown, TestError, TestResult, battery_at, taskbar};
use crate::metrics::{SIGNAL, SIGNAL_NOTCH_RIGHT, SIGNAL_NOTCH_RIGHT_RAIL, SIGNAL_RAIL};
use crate::part::Part;
use crate::{BackButton, TaskbarState};

fn with_signal(
    placement: (TaskbarEdge, Side),
    signal: Option<SignalBars>,
    mobile_network: Option<MobileNetwork>,
) -> Result<Shown, TestError> {
    let state = taskbar(None, BackButton::Hidden)?;
    let device = DeviceStatus {
        signal,
        mobile_network,
        battery: battery_at(80, BatteryPower::OnBattery),
    };
    Shown::new(placement, TaskbarState { device, ..state })
}

fn drawn_texts(shown: &Shown) -> Vec<String> {
    shown
        .screen
        .commands()
        .into_iter()
        .filter_map(|command| match command {
            DrawCommand::Text { text, .. } => Some(text),
            _ => None,
        })
        .collect()
}

fn signal_icons() -> Result<[(SignalBars, &'static Icon); 5], TestError> {
    Ok([
        (SignalBars::NoneOrUnknown, lucide::SIGNAL_ZERO.icon()?),
        (SignalBars::Poor, lucide::SIGNAL_LOW.icon()?),
        (SignalBars::Moderate, lucide::SIGNAL_MEDIUM.icon()?),
        (SignalBars::Good, lucide::SIGNAL_HIGH.icon()?),
        (SignalBars::Great, lucide::SIGNAL.icon()?),
    ])
}

fn outline_of(icon: &Icon) -> Vec<(Point, Vec<Segment>)> {
    (icon.paths.iter())
        .map(|path| (path.start, path.segments.to_vec()))
        .collect()
}

fn drawn_signal_paths(shown: &Shown) -> Result<Vec<(Point, Vec<Segment>)>, TestError> {
    let outlines: Vec<_> = (signal_icons()?.into_iter())
        .flat_map(|(_, icon)| outline_of(icon))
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

#[test]
fn the_signal_shows_the_lucide_signal_of_its_bars() -> TestResult {
    let bottom = (TaskbarEdge::Bottom, Side::Left);
    for (bars, icon) in signal_icons()? {
        let shown = with_signal(bottom, Some(bars), None)?;
        assert_eq!(drawn_signal_paths(&shown)?, outline_of(icon), "{bars:?}");
    }
    Ok(())
}

#[test]
fn the_signal_is_named_by_its_bars_inside_the_status_on_every_edge() -> TestResult {
    for placement in PLACEMENTS {
        let shown = with_signal(placement, Some(SignalBars::Good), None)?;
        let signal = shown.bounds(Part::Signal)?;
        let status = shown.bounds(Part::Status)?;
        assert!(
            librehup_screens_test_support::encloses(status, signal),
            "{placement:?} {signal:?} {status:?}"
        );
        assert!(!shown.composes(Part::MobileNetwork));
        let nodes = shown.screen.view().accessibility().nodes.values();
        let name = (nodes.filter(|node| node.bounds == signal)).find_map(|node| node.name.clone());
        assert_eq!(
            name.as_deref(),
            Some("Mobile signal, 3 of 4 bars"),
            "{placement:?}"
        );
    }
    Ok(())
}

#[test]
fn the_signal_shows_network_generation_in_the_notch_on_every_edge() -> TestResult {
    let cases = [
        (MobileNetwork::FiveGPlus, "5G+", "5G+"),
        (MobileNetwork::Edge, "E", "EDGE"),
    ];
    for (network, visual, spoken) in cases {
        for placement in PLACEMENTS {
            let shown = with_signal(placement, Some(SignalBars::Great), Some(network))?;
            let island = shown.bounds(Part::Island)?;
            let status = shown.bounds(Part::Status)?;
            let signal = shown.bounds(Part::Signal)?;
            let badge = shown.bounds(Part::MobileNetwork)?;
            let (side, notch_right) = match placement.0 {
                TaskbarEdge::Bottom => (SIGNAL, SIGNAL_NOTCH_RIGHT),
                TaskbarEdge::Side => (SIGNAL_RAIL, SIGNAL_NOTCH_RIGHT_RAIL),
            };
            let icon_x = signal.bottom_right().x - side;
            let bar4_x = side * (17.0 / 24.0);
            let badge_right = badge.bottom_right().x;
            assert!(
                librehup_screens_test_support::encloses(island, status),
                "{network:?} {placement:?} {status:?} {island:?}"
            );
            assert!(
                librehup_screens_test_support::encloses(status, signal),
                "{network:?} {placement:?} {signal:?} {status:?}"
            );
            assert!(
                librehup_screens_test_support::encloses(signal, badge),
                "{network:?} {placement:?} {badge:?} {signal:?}"
            );
            assert!(
                ((badge_right - icon_x) - notch_right).get().abs() < 1e-6,
                "{network:?} {placement:?} badge_right={badge_right:?} icon_x={icon_x:?} notch_right={notch_right:?}",
            );
            assert!(
                badge_right <= icon_x + bar4_x,
                "{network:?} {placement:?} badge_right={badge_right:?} icon_x={icon_x:?} bar4_x={bar4_x:?}",
            );
            if network == MobileNetwork::Edge {
                assert!(
                    badge.x > icon_x,
                    "narrow badge should tuck inside the icon notch: {placement:?} badge={badge:?} icon_x={icon_x:?}"
                );
                assert!(
                    (signal.width - side).get().abs() < 1e-6,
                    "narrow badge should not widen the icon: {placement:?} signal={signal:?} side={side:?}"
                );
            }
            assert!(drawn_texts(&shown).iter().any(|text| text == visual));
            let nodes = shown.screen.view().accessibility().nodes.values();
            let name =
                (nodes.filter(|node| node.bounds == signal)).find_map(|node| node.name.clone());
            assert_eq!(
                name.as_deref(),
                Some(format!("{spoken}, mobile signal, 4 of 4 bars").as_str()),
                "{network:?} {placement:?}"
            );
        }
    }
    Ok(())
}

#[test]
fn the_signal_uses_spoken_network_names_for_accessibility() -> TestResult {
    let bottom = (TaskbarEdge::Bottom, Side::Left);
    let cases = [
        (MobileNetwork::FiveG, "5G", "5G"),
        (MobileNetwork::HPlus, "H+", "HSPA+"),
        (MobileNetwork::Edge, "E", "EDGE"),
        (MobileNetwork::Gprs, "G", "GPRS"),
    ];
    for (network, visual, spoken) in cases {
        let shown = with_signal(bottom, Some(SignalBars::Good), Some(network))?;
        assert!(drawn_texts(&shown).iter().any(|text| text == visual));
        let signal = shown.bounds(Part::Signal)?;
        let nodes = shown.screen.view().accessibility().nodes.values();
        let name = (nodes.filter(|node| node.bounds == signal)).find_map(|node| node.name.clone());
        assert_eq!(
            name.as_deref(),
            Some(format!("{spoken}, mobile signal, 3 of 4 bars").as_str()),
            "{network:?}"
        );
    }
    Ok(())
}

#[test]
fn network_generation_hides_when_signal_is_none_or_unknown() -> TestResult {
    let shown = with_signal(
        (TaskbarEdge::Bottom, Side::Left),
        Some(SignalBars::NoneOrUnknown),
        Some(MobileNetwork::FiveGPlus),
    )?;
    assert!(shown.composes(Part::Signal));
    assert!(!shown.composes(Part::MobileNetwork));
    assert!(!drawn_texts(&shown).iter().any(|text| text == "5G+"));
    let signal = shown.bounds(Part::Signal)?;
    let nodes = shown.screen.view().accessibility().nodes.values();
    let name = (nodes.filter(|node| node.bounds == signal)).find_map(|node| node.name.clone());
    assert_eq!(name.as_deref(), Some("Mobile signal, 0 of 4 bars"));
    Ok(())
}

#[test]
fn a_device_without_a_mobile_radio_shows_no_signal() -> TestResult {
    let shown = with_signal(
        (TaskbarEdge::Bottom, Side::Left),
        None,
        Some(MobileNetwork::FiveG),
    )?;
    assert!(!shown.composes(Part::Signal));
    assert!(!shown.composes(Part::MobileNetwork));
    assert_eq!(drawn_signal_paths(&shown)?, Vec::new());
    assert!(shown.composes(Part::Battery));
    Ok(())
}
