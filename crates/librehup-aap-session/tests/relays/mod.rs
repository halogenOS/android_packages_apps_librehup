// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use librehup_aap_control::Command as ControlCommand;
use librehup_aap_input::{Event as InputEvent, Position, TouchAction, vehicle_touch};
use librehup_aap_media::{AudioCommand, AudioEvent, AudioSinkKind, VideoEvent, Writability};
use librehup_aap_session::{Command, Event, vehicle_video};
use librehup_projection_api::{
    FramePosition, PixelRect, TouchAction as VehicleTouchAction, TransportKind, VehicleTouch,
};

use super::support::{
    GUIDANCE_AUDIO_CHANNEL, Harness, INPUT_CHANNEL, MEDIA_AUDIO_CHANNEL, NOW, SYSTEM_AUDIO_CHANNEL,
    TestError, TestResult, VIDEO_CHANNEL, focus, full_discovery, media_configuration, touch_report,
    ui_config_left_margin, video_channel_with_pixel_aspect_ratio,
};

#[test]
fn media_only_and_guidance_only_focus_start_only_their_own_sinks() -> TestResult {
    for (mode, expected_held) in [(6, [true, false, false]), (7, [false, true, false])] {
        let mut harness = discovered()?;
        drop(harness.sent()?);
        harness.receive(0, 19, &focus(3), false)?;
        harness.receive(0, 19, &focus(mode), false)?;
        let sinks = [
            (MEDIA_AUDIO_CHANNEL, AudioSinkKind::Media),
            (GUIDANCE_AUDIO_CHANNEL, AudioSinkKind::Guidance),
            (SYSTEM_AUDIO_CHANNEL, AudioSinkKind::System),
        ];
        for (index, (channel, sink)) in sinks.iter().enumerate() {
            harness.open(*channel)?;
            let setup = harness.sent()?;
            assert_eq!(setup.len(), 1);
            assert_eq!(setup[0].id, 0x8000);
            harness.receive(*channel, 0x8003, &media_configuration(), false)?;
            harness.start_audio(*sink)?;
            let started = harness.sent()?;
            assert_eq!(
                started.len(),
                usize::from(expected_held[index]),
                "mode {mode}, channel {channel}"
            );
            if expected_held[index] {
                assert_eq!(started[0].id, 0x8001);
            }
        }

        for (_, sink) in sinks {
            let _reply = harness
                .session
                .command(
                    sink.command(AudioCommand::Frame {
                        timestamp: Duration::ZERO,
                        bytes: vec![1],
                    }),
                    NOW,
                )
                .map_err(|_| TestError::ExpectedFailure)?;
        }
        let sent = harness.sent()?;
        assert_eq!(sent.len(), 1);
        let expected_channel = sinks[expected_held
            .iter()
            .position(|held| *held)
            .ok_or(TestError::ExpectedFailure)?]
        .0;
        assert_eq!(sent[0].channel, expected_channel);
        let events = harness.session.take_events();
        for (index, (_, sink)) in sinks.iter().enumerate() {
            if expected_held[index] {
                assert!(events.iter().any(|event| matches!(
                    sink.event(event),
                    Some(AudioEvent::WritabilityChanged(Writability::Writable))
                )));
            } else {
                assert!(events.iter().any(|event| matches!(
                    sink.event(event),
                    Some(AudioEvent::PacketNotSent(Writability::Stopped))
                )));
            }
        }
    }
    Ok(())
}

#[test]
fn release_after_a_grant_stops_every_audio_sink() -> TestResult {
    let mut harness = discovered()?;
    drop(harness.sent()?);
    harness.receive(0, 19, &focus(1), false)?;
    for (channel, sink) in [
        (MEDIA_AUDIO_CHANNEL, AudioSinkKind::Media),
        (GUIDANCE_AUDIO_CHANNEL, AudioSinkKind::Guidance),
        (SYSTEM_AUDIO_CHANNEL, AudioSinkKind::System),
    ] {
        harness.open(channel)?;
        drop(harness.sent()?);
        harness.receive(channel, 0x8003, &media_configuration(), false)?;
        harness.start_audio(sink)?;
        let started = harness.sent()?;
        assert_eq!(started.len(), 1);
        assert_eq!(started[0].id, 0x8001);
    }

    let _reply = harness
        .session
        .command(Command::new(ControlCommand::ReleaseAudioFocus), NOW)
        .map_err(|_| TestError::ExpectedFailure)?;
    let sent = harness.sent()?;
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].body, [8, 4]);
    let events = harness.session.take_events();
    for sink in [
        AudioSinkKind::Media,
        AudioSinkKind::Guidance,
        AudioSinkKind::System,
    ] {
        assert!(events.iter().any(|event| matches!(
            sink.event(event),
            Some(AudioEvent::WritabilityChanged(Writability::Stopped))
        )));
    }
    harness.receive(0, 19, &focus(3), false)?;
    assert!(harness.sent()?.is_empty());
    Ok(())
}

#[test]
fn coalesced_video_start_enables_the_following_touch() -> TestResult {
    let mut harness = discovered()?;
    drop(harness.sent()?);
    prepare_input(&mut harness)?;
    configure_video(&mut harness)?;
    harness.receive_coalesced(&[
        (VIDEO_CHANNEL, 0x8008, &focus(1), false),
        (INPUT_CHANNEL, 0x8001, &touch_report(7, 0, 0), false),
    ])?;
    assert!(has_pointer(
        &harness.session.take_events(),
        7,
        TouchAction::Down
    ));
    Ok(())
}

#[test]
fn coalesced_display_update_geometry_applies_to_the_following_touch() -> TestResult {
    let mut harness = projecting_input()?;
    harness.receive_coalesced(&[
        (VIDEO_CHANNEL, 0x8009, &ui_config_left_margin(100), false),
        (INPUT_CHANNEL, 0x8001, &touch_report(8, 0, 0), false),
    ])?;
    let events = harness.session.take_events();
    let expected = Position {
        x: 100.0 / 1_280.0,
        y: 0.0,
    };
    assert!(
        events.iter().any(|event| matches!(
            event.get::<InputEvent>(),
            Some(InputEvent::Pointer(pointer))
                if pointer.pointer_id == 8
                    && pointer.action == TouchAction::Down
                    && pointer.position == expected
        )),
        "{events:?}"
    );
    Ok(())
}

#[test]
fn the_display_and_the_touches_of_the_session_reach_the_vehicle_screen_as_its_video_and_touches()
-> TestResult {
    let mut harness = projecting_input()?;
    harness.receive_coalesced(&[
        (VIDEO_CHANNEL, 0x8009, &ui_config_left_margin(100), false),
        (INPUT_CHANNEL, 0x8001, &touch_report(8, 0, 0), false),
    ])?;
    let events = harness.session.take_events();
    let display = events
        .iter()
        .find_map(|event| match event.get::<VideoEvent>() {
            Some(VideoEvent::DisplayChanged(display)) => Some(display),
            _ => None,
        })
        .ok_or(TestError::ExpectedFailure)?;
    let pointer = events
        .iter()
        .find_map(|event| match event.get::<InputEvent>() {
            Some(InputEvent::Pointer(pointer)) => Some(*pointer),
            _ => None,
        })
        .ok_or(TestError::ExpectedFailure)?;

    let video = vehicle_video(display).map_err(|_| TestError::ExpectedFailure)?;
    let content = PixelRect {
        left: 100,
        top: 0,
        width: 1_180,
        height: 720,
    };
    assert_eq!(video.content(), content);
    assert_eq!(video.dpi().get(), 160);
    let touch = VehicleTouch {
        action: VehicleTouchAction::Down,
        pointer: 8,
        position: FramePosition {
            x: 100.0 / 1_280.0,
            y: 0.0,
        },
    };
    assert_eq!(vehicle_touch(pointer), touch);
    Ok(())
}

#[test]
fn coalesced_focus_loss_rejects_the_following_touch() -> TestResult {
    let mut harness = projecting_input()?;
    harness.receive_coalesced(&[
        (VIDEO_CHANNEL, 0x8008, &focus(2), false),
        (INPUT_CHANNEL, 0x8001, &touch_report(9, 0, 0), false),
    ])?;
    assert!(!has_pointer(
        &harness.session.take_events(),
        9,
        TouchAction::Down
    ));
    Ok(())
}

#[test]
fn a_vehicle_with_pixels_wider_than_tall_gets_a_vehicle_video_that_keeps_their_shape() -> TestResult
{
    let mut harness = Harness::authenticated(TransportKind::Usb)?;
    harness.discover(&[video_channel_with_pixel_aspect_ratio(VIDEO_CHANNEL, 15_000)])?;
    drop(harness.sent()?);
    configure_video(&mut harness)?;

    let events = harness.session.take_events();
    let display = events
        .iter()
        .find_map(|event| match event.get::<VideoEvent>() {
            Some(VideoEvent::DisplayChanged(display)) => Some(display),
            _ => None,
        })
        .ok_or(TestError::ExpectedFailure)?;
    let video = vehicle_video(display).map_err(|_| TestError::ExpectedFailure)?;

    let (across, down) = video.pixel_aspect_ratio().square_pixels();
    assert_eq!(
        (across.to_bits(), down.to_bits()),
        (1.5_f64.to_bits(), 1.0_f64.to_bits())
    );
    Ok(())
}

fn discovered() -> TestResult<Harness> {
    let mut harness = Harness::authenticated(TransportKind::Usb)?;
    harness.discover(&full_discovery())?;
    Ok(harness)
}

fn prepare_input(harness: &mut Harness) -> TestResult {
    harness.open(INPUT_CHANNEL)?;
    drop(harness.sent()?);
    harness.receive(INPUT_CHANNEL, 0x8003, &[8, 0], false)
}

fn configure_video(harness: &mut Harness) -> TestResult {
    harness.open(VIDEO_CHANNEL)?;
    drop(harness.sent()?);
    harness.receive(VIDEO_CHANNEL, 0x8003, &media_configuration(), false)
}

fn projecting_input() -> TestResult<Harness> {
    let mut harness = discovered()?;
    drop(harness.sent()?);
    prepare_input(&mut harness)?;
    configure_video(&mut harness)?;
    harness.receive(VIDEO_CHANNEL, 0x8008, &focus(1), false)?;
    drop(harness.sent()?);
    drop(harness.session.take_events());
    Ok(harness)
}

fn has_pointer(events: &[Event], pointer_id: u32, action: TouchAction) -> bool {
    events.iter().any(|event| {
        matches!(
            event.get::<InputEvent>(),
            Some(InputEvent::Pointer(pointer))
                if pointer.pointer_id == pointer_id && pointer.action == action
        )
    })
}
