// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::{ColorScheme, Dp, Rect, Size};
use librehup_media_core::{
    Media, NowPlaying, PackageName, PlaybackState, SourceApp, TransportAction,
};
use librehup_screens_test_support::encloses;
use librehup_settings_core::{
    BatteryPower, DeviceStatus, MobileNetwork, Side, SignalBars, TaskbarEdge, TimeOfDay,
};

use super::{EVERY_KEY, Shown, TestApp, TestError, TestResult, battery_at};
use crate::metrics::TITLE_MIN;
use crate::part::Part;
use crate::{
    BackButton, HomeSlot, LauncherButton, MediaApp, ShownTrack, SlotPresence, TaskbarAction,
    TaskbarDock, TaskbarMode, TaskbarState,
};

const COMPACT_WIDE: Size = Size::new(Dp::new(1036.6), Dp::new(465.7));

fn sample_track() -> Option<ShownTrack> {
    let media = Media {
        title: Some("Evening Drive".to_owned()),
        artist: Some("The Drivers".to_owned()),
        album: None,
        cover: None,
        progress: None,
    };
    let source = SourceApp {
        package: PackageName::new("org.example.player"),
        label: "Player".to_owned(),
        icon: None,
    };
    let actions = EVERY_KEY.into_iter().collect();
    let playing = NowPlaying::Loaded {
        state: Some(PlaybackState::Playing),
        media: &media,
        actions: &actions,
        source: &source,
    };
    ShownTrack::of(playing, None, None, MediaApp::OpensFullScreen)
}

fn slot(app: TestApp, presence: SlotPresence) -> HomeSlot<TestApp> {
    HomeSlot {
        app,
        name: app.to_owned(),
        icon: None,
        badge: None,
        presence,
    }
}

fn four_slots(active_place: usize, active_presence: SlotPresence) -> Vec<HomeSlot<TestApp>> {
    ["Maps", "Navigation", "Phone", "Settings"]
        .into_iter()
        .enumerate()
        .map(|(place, app)| {
            let presence = if place == active_place {
                active_presence
            } else {
                SlotPresence::Away
            };
            slot(app, presence)
        })
        .collect()
}

fn full_state(
    media: Option<ShownTrack>,
    back: BackButton,
    network: MobileNetwork,
    home_slots: Vec<HomeSlot<TestApp>>,
) -> Result<TaskbarState<TestApp>, TestError> {
    Ok(TaskbarState {
        time: TimeOfDay::new(10, 54)?,
        device: DeviceStatus {
            signal: Some(SignalBars::Great),
            mobile_network: Some(network),
            battery: battery_at(100, BatteryPower::OnBattery),
        },
        mode: TaskbarMode::Interactive {
            media,
            back,
            launcher: LauncherButton::ShowLauncher,
            home_slots,
            dock: TaskbarDock::Floating,
        },
    })
}

fn is_visible(bounds: Rect) -> bool {
    bounds.width > Dp::ZERO && bounds.height > Dp::ZERO
}

fn discs_bounds(shown: &Shown, back: BackButton) -> Result<Rect, TestError> {
    let launcher = shown.bounds(Part::Launcher)?;
    if back == BackButton::Hidden {
        return Ok(launcher);
    }
    let back_bounds = shown.bounds(Part::Back)?;
    let x = launcher.x.min(back_bounds.x);
    let y = launcher.y.min(back_bounds.y);
    let right = (launcher.x + launcher.width).max(back_bounds.x + back_bounds.width);
    let bottom = (launcher.y + launcher.height).max(back_bounds.y + back_bounds.height);
    Ok(Rect::new(x, y, right - x, bottom - y))
}

fn assert_status_enclosed(shown: &Shown, context: &str) -> Result<Rect, TestError> {
    let island = shown.bounds(Part::Island)?;
    let status = shown.bounds(Part::Status)?;
    let battery = shown.bounds(Part::Battery)?;
    let percent = shown.bounds(Part::BatteryPercent)?;
    let signal = shown.bounds(Part::Signal)?;
    assert!(
        encloses(island, status),
        "{context}: status {status:?} outside island {island:?}"
    );
    assert!(
        encloses(island, battery),
        "{context}: battery {battery:?} outside island {island:?}"
    );
    assert!(
        encloses(island, percent),
        "{context}: battery percent {percent:?} outside island {island:?}"
    );
    assert!(
        encloses(island, signal),
        "{context}: signal {signal:?} outside island {island:?}"
    );
    Ok(island)
}

fn assert_no_horizontal_overlap(rects: &[(&str, Rect)], context: &str) {
    for pair in rects.windows(2) {
        let ((first_name, first), (second_name, second)) = (pair[0], pair[1]);
        assert!(
            first.x + first.width <= second.x,
            "{context}: {first_name} {first:?} overlaps {second_name} {second:?}"
        );
    }
}

fn assert_no_vertical_overlap(rects: &[(&str, Rect)], context: &str) {
    for pair in rects.windows(2) {
        let ((first_name, first), (second_name, second)) = (pair[0], pair[1]);
        assert!(
            first.y + first.height <= second.y,
            "{context}: {first_name} {first:?} overlaps {second_name} {second:?}"
        );
    }
}

#[test]
fn compact_wide_bottom_bar_fits_four_home_slots_media_and_full_status_without_overflow()
-> TestResult {
    for side in [Side::Left, Side::Right] {
        for back in [BackButton::Hidden, BackButton::Shown] {
            for network in [
                MobileNetwork::FiveGPlus,
                MobileNetwork::FiveG,
                MobileNetwork::FourG,
            ] {
                let context = format!("compact wide {side:?} {back:?} {network:?}");
                let state = full_state(
                    sample_track(),
                    back,
                    network,
                    four_slots(0, SlotPresence::Focused),
                )?;
                let mut shown = Shown::in_viewport(
                    (TaskbarEdge::Bottom, side),
                    state,
                    ColorScheme::Dark,
                    COMPACT_WIDE,
                )?;
                let island = assert_status_enclosed(&shown, &context)?;
                let discs = discs_bounds(&shown, back)?;
                let slots = shown.bounds(Part::HomeSlots)?;
                let media = shown.bounds(Part::MediaWell)?;
                let status = shown.bounds(Part::Status)?;
                let title = shown.bounds(Part::Title)?;

                assert!(encloses(island, discs), "{context}: {discs:?} {island:?}");
                assert!(encloses(island, slots), "{context}: {slots:?} {island:?}");
                assert!(encloses(island, media), "{context}: {media:?} {island:?}");
                assert!(is_visible(title), "{context}: title should remain visible");
                assert!(
                    title.width >= TITLE_MIN,
                    "{context}: title width {:?} below floor {:?}",
                    title.width,
                    TITLE_MIN
                );
                assert!(encloses(media, title), "{context}: {title:?} {media:?}");
                for part in [Part::Identity, Part::Previous, Part::PlayPause, Part::Next] {
                    let bounds = shown.bounds(part)?;
                    assert!(is_visible(bounds), "{context}: {part:?} hidden");
                    assert!(encloses(media, bounds), "{context}: {part:?} {bounds:?}");
                }
                for place in 0..4 {
                    let bounds = shown.bounds(Part::HomeSlot { place })?;
                    assert!(is_visible(bounds), "{context}: slot {place} hidden");
                    assert!(encloses(island, bounds), "{context}: slot {place}");
                }

                let ordered = match side {
                    Side::Left => [
                        ("discs", discs),
                        ("slots", slots),
                        ("media", media),
                        ("status", status),
                    ],
                    Side::Right => [
                        ("status", status),
                        ("media", media),
                        ("slots", slots),
                        ("discs", discs),
                    ],
                };
                assert_no_horizontal_overlap(&ordered, &context);
                assert_eq!(
                    shown.tap(Part::HomeSlot { place: 3 })?,
                    [TaskbarAction::ShowHomeApp("Settings")],
                    "{context}"
                );
                assert_eq!(
                    shown.tap(Part::PlayPause)?,
                    [TaskbarAction::Media(TransportAction::Pause)],
                    "{context}"
                );
            }
        }
    }
    Ok(())
}

fn visible_slot_places(shown: &Shown) -> Result<Vec<usize>, TestError> {
    let mut visible = Vec::new();
    for place in 0..4 {
        if is_visible(shown.bounds(Part::HomeSlot { place })?) {
            visible.push(place);
        }
    }
    Ok(visible)
}

fn bar_ordered_visible(
    shown: &Shown,
    side: Side,
    back: BackButton,
) -> Result<Vec<(&'static str, Rect)>, TestError> {
    let mut parts = Vec::new();
    let discs = discs_bounds(shown, back)?;
    let slots = shown.bounds(Part::HomeSlots)?;
    let media = shown.bounds(Part::MediaWell)?;
    let status = shown.bounds(Part::Status)?;
    match side {
        Side::Left => {
            parts.push(("discs", discs));
            if is_visible(slots) {
                parts.push(("slots", slots));
            }
            if is_visible(media) {
                parts.push(("media", media));
            }
            parts.push(("status", status));
        }
        Side::Right => {
            parts.push(("status", status));
            if is_visible(media) {
                parts.push(("media", media));
            }
            if is_visible(slots) {
                parts.push(("slots", slots));
            }
            parts.push(("discs", discs));
        }
    }
    Ok(parts)
}

#[test]
fn narrow_bottom_bar_sheds_title_then_skips_while_keeping_all_slots_and_status() -> TestResult {
    for side in [Side::Left, Side::Right] {
        for active_presence in [SlotPresence::Focused, SlotPresence::Covered] {
            let make_state = || {
                full_state(
                    sample_track(),
                    BackButton::Hidden,
                    MobileNetwork::FiveG,
                    four_slots(2, active_presence),
                )
            };

            let title_shed = Shown::in_viewport(
                (TaskbarEdge::Bottom, side),
                make_state()?,
                ColorScheme::Dark,
                Size::new(Dp::new(920.0), Dp::new(480.0)),
            )?;
            let context = format!("920dp {side:?} {active_presence:?}");
            let island = assert_status_enclosed(&title_shed, &context)?;
            assert!(!is_visible(title_shed.bounds(Part::Title)?), "{context}");
            assert!(is_visible(title_shed.bounds(Part::Previous)?), "{context}");
            assert!(is_visible(title_shed.bounds(Part::PlayPause)?), "{context}");
            assert!(is_visible(title_shed.bounds(Part::Next)?), "{context}");
            assert_eq!(visible_slot_places(&title_shed)?, [0, 1, 2, 3], "{context}");
            assert!(
                encloses(island, title_shed.bounds(Part::MediaWell)?),
                "{context}"
            );
            assert_no_horizontal_overlap(
                &bar_ordered_visible(&title_shed, side, BackButton::Hidden)?,
                &context,
            );

            let skips_shed = Shown::in_viewport(
                (TaskbarEdge::Bottom, side),
                make_state()?,
                ColorScheme::Dark,
                Size::new(Dp::new(800.0), Dp::new(480.0)),
            )?;
            let context = format!("800dp {side:?} {active_presence:?}");
            let island = assert_status_enclosed(&skips_shed, &context)?;
            assert!(!is_visible(skips_shed.bounds(Part::Title)?), "{context}");
            assert!(!is_visible(skips_shed.bounds(Part::Previous)?), "{context}");
            assert!(!is_visible(skips_shed.bounds(Part::Next)?), "{context}");
            assert!(is_visible(skips_shed.bounds(Part::Identity)?), "{context}");
            assert!(is_visible(skips_shed.bounds(Part::PlayPause)?), "{context}");
            assert_eq!(visible_slot_places(&skips_shed)?, [0, 1, 2, 3], "{context}");
            assert!(
                encloses(island, skips_shed.bounds(Part::MediaWell)?),
                "{context}"
            );
            assert_no_horizontal_overlap(
                &bar_ordered_visible(&skips_shed, side, BackButton::Hidden)?,
                &context,
            );
        }
    }
    Ok(())
}

#[test]
fn very_narrow_bottom_bar_sheds_excess_slots_then_media_while_preserving_active_slot_and_status()
-> TestResult {
    for side in [Side::Left, Side::Right] {
        for active_presence in [SlotPresence::Focused, SlotPresence::Covered] {
            let make_state = || {
                full_state(
                    sample_track(),
                    BackButton::Hidden,
                    MobileNetwork::FiveG,
                    four_slots(2, active_presence),
                )
            };

            let slots_shed = Shown::in_viewport(
                (TaskbarEdge::Bottom, side),
                make_state()?,
                ColorScheme::Dark,
                Size::new(Dp::new(600.0), Dp::new(480.0)),
            )?;
            let context = format!("600dp {side:?} {active_presence:?}");
            let island = assert_status_enclosed(&slots_shed, &context)?;
            let kept = visible_slot_places(&slots_shed)?;
            assert!(
                kept.len() < 4,
                "{context}: expected shed slots, got {kept:?}"
            );
            assert!(
                kept.contains(&2),
                "{context}: active slot 2 must be preserved, got {kept:?}"
            );
            assert!(is_visible(slots_shed.bounds(Part::PlayPause)?), "{context}");
            assert!(!is_visible(slots_shed.bounds(Part::Previous)?), "{context}");
            assert!(!is_visible(slots_shed.bounds(Part::Title)?), "{context}");
            assert!(
                encloses(island, slots_shed.bounds(Part::MediaWell)?),
                "{context}"
            );
            assert_no_horizontal_overlap(
                &bar_ordered_visible(&slots_shed, side, BackButton::Hidden)?,
                &context,
            );

            let media_shed = Shown::in_viewport(
                (TaskbarEdge::Bottom, side),
                make_state()?,
                ColorScheme::Dark,
                Size::new(Dp::new(440.0), Dp::new(480.0)),
            )?;
            let context = format!("440dp {side:?} {active_presence:?}");
            let island = assert_status_enclosed(&media_shed, &context)?;
            assert!(
                !is_visible(media_shed.bounds(Part::MediaWell)?),
                "{context}"
            );
            for place in visible_slot_places(&media_shed)? {
                assert!(
                    encloses(island, media_shed.bounds(Part::HomeSlot { place })?),
                    "{context}: slot {place}"
                );
            }
            assert_no_horizontal_overlap(
                &bar_ordered_visible(&media_shed, side, BackButton::Hidden)?,
                &context,
            );
        }
    }
    Ok(())
}

#[test]
fn compact_wide_vertical_rail_keeps_status_media_and_fitting_slots_inside_island() -> TestResult {
    for side in [Side::Left, Side::Right] {
        for back in [BackButton::Hidden, BackButton::Shown] {
            let context = format!("compact wide rail {side:?} {back:?}");
            let state = full_state(
                sample_track(),
                back,
                MobileNetwork::FiveG,
                four_slots(2, SlotPresence::Focused),
            )?;
            let shown = Shown::in_viewport(
                (TaskbarEdge::Side, side),
                state,
                ColorScheme::Dark,
                COMPACT_WIDE,
            )?;
            let island = assert_status_enclosed(&shown, &context)?;
            let status = shown.bounds(Part::Status)?;
            let media = shown.bounds(Part::MediaWell)?;
            let slots = shown.bounds(Part::HomeSlots)?;
            let discs = discs_bounds(&shown, back)?;

            assert!(is_visible(media), "{context}: media should fit on rail");
            assert!(encloses(island, media), "{context}: {media:?} {island:?}");
            assert!(encloses(island, discs), "{context}: {discs:?} {island:?}");

            let kept = visible_slot_places(&shown)?;
            for &place in &kept {
                let bounds = shown.bounds(Part::HomeSlot { place })?;
                assert!(encloses(island, bounds), "{context}: slot {place}");
            }
            if !kept.is_empty() {
                assert!(
                    kept.contains(&2),
                    "{context}: active slot 2 must be kept first, got {kept:?}"
                );
            }

            let mut ordered = vec![("status", status), ("media", media)];
            if is_visible(slots) {
                ordered.push(("slots", slots));
            }
            ordered.push(("discs", discs));
            assert_no_vertical_overlap(&ordered, &context);
        }
    }
    Ok(())
}

#[test]
fn compact_wide_vertical_rail_adapts_without_media_and_on_short_viewport() -> TestResult {
    for side in [Side::Left, Side::Right] {
        let no_media_context = format!("compact wide rail no media {side:?}");
        let no_media_state = full_state(
            None,
            BackButton::Hidden,
            MobileNetwork::FiveG,
            four_slots(2, SlotPresence::Focused),
        )?;
        let no_media = Shown::in_viewport(
            (TaskbarEdge::Side, side),
            no_media_state,
            ColorScheme::Dark,
            COMPACT_WIDE,
        )?;
        let island = assert_status_enclosed(&no_media, &no_media_context)?;
        let kept = visible_slot_places(&no_media)?;
        assert!(
            !kept.is_empty() && kept.len() < 4,
            "{no_media_context}: expected partial slots, got {kept:?}"
        );
        assert!(
            kept.contains(&2),
            "{no_media_context}: active slot 2 must be preserved, got {kept:?}"
        );
        assert!(
            encloses(island, no_media.bounds(Part::HomeSlots)?),
            "{no_media_context}"
        );
        assert_no_vertical_overlap(
            &[
                ("status", no_media.bounds(Part::Status)?),
                ("slots", no_media.bounds(Part::HomeSlots)?),
                ("discs", discs_bounds(&no_media, BackButton::Hidden)?),
            ],
            &no_media_context,
        );

        let short_context = format!("short rail {side:?}");
        let short_state = full_state(
            sample_track(),
            BackButton::Hidden,
            MobileNetwork::FiveG,
            four_slots(2, SlotPresence::Focused),
        )?;
        let short = Shown::in_viewport(
            (TaskbarEdge::Side, side),
            short_state,
            ColorScheme::Dark,
            Size::new(COMPACT_WIDE.width, Dp::new(340.0)),
        )?;
        let island = assert_status_enclosed(&short, &short_context)?;
        assert!(
            !is_visible(short.bounds(Part::MediaWell)?),
            "{short_context}"
        );
        for place in visible_slot_places(&short)? {
            assert!(
                encloses(island, short.bounds(Part::HomeSlot { place })?),
                "{short_context}: slot {place}"
            );
        }
    }
    Ok(())
}
