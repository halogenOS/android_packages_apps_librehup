// SPDX-License-Identifier: GPL-3.0-only
use std::num::NonZeroU32;

use librehup_aap_driver::{DriverEvent, SessionEnd, SessionEvent};
use librehup_aap_input::{Event as InputEvent, Key, KeyEvent};
use librehup_aap_media::{VideoCodec, VideoEvent, Writability};
use librehup_media_core::MediaAction;
use librehup_projection_api::{
    ContentInsets, FramePosition, PixelAspectRatio, PixelInsets, PixelRect, PixelSize, ShellKey,
    TouchAction, VehicleTouch, VehicleVideo, VehicleVideoError,
};
use librehup_vehicle_video::{
    RunChange, RunFormat, RunInput, RunPlanner, RunStart, Unstartable, VehicleDisplay,
};

const SIXTY: NonZeroU32 = NonZeroU32::MIN.saturating_add(59);

fn video(width: u32, height: u32, left_inset: u32) -> Result<VehicleVideo, VehicleVideoError> {
    video_with_pixels(width, height, left_inset, 1.0)
}

fn video_with_pixels(
    width: u32,
    height: u32,
    left_inset: u32,
    pixel_aspect_ratio: f64,
) -> Result<VehicleVideo, VehicleVideoError> {
    VehicleVideo::new(
        PixelSize { width, height },
        PixelRect {
            left: 0,
            top: 0,
            width,
            height,
        },
        ContentInsets {
            now: PixelInsets {
                left: left_inset,
                ..PixelInsets::default()
            },
            stable: None,
        },
        Vec::new(),
        160,
        PixelAspectRatio::new(pixel_aspect_ratio)?,
    )
}

fn display(width: u32, height: u32, left_inset: u32) -> Result<VehicleDisplay, VehicleVideoError> {
    Ok(VehicleDisplay {
        video: video(width, height, left_inset)?,
        frames_per_second: SIXTY,
    })
}

fn format(width: u32, height: u32) -> RunFormat {
    RunFormat {
        codec: VideoCodec::H264Baseline,
        frame: PixelSize { width, height },
        frames_per_second: SIXTY,
    }
}

fn described(width: u32, height: u32) -> Result<RunPlanner, VehicleVideoError> {
    let mut planner = RunPlanner::new();
    assert_eq!(planner.follow_codec(VideoCodec::H264Baseline), []);
    assert_eq!(planner.follow_display(Ok(display(width, height, 0)?)), []);
    Ok(planner)
}

fn touch() -> VehicleTouch {
    VehicleTouch {
        action: TouchAction::Down,
        pointer: 0,
        position: FramePosition { x: 0.5, y: 0.5 },
    }
}

fn started(changes: &[RunChange]) -> Option<RunStart> {
    changes.iter().find_map(|change| match change {
        RunChange::Start(start) => Some(start.clone()),
        _ => None,
    })
}

#[test]
fn a_run_starts_when_the_vehicle_can_receive_video() -> Result<(), VehicleVideoError> {
    let mut planner = described(1280, 720)?;

    let changes = planner.follow_writability(Writability::Writable);

    let Some(start) = started(&changes) else {
        panic!("no run started: {changes:?}");
    };
    assert_eq!(changes.len(), 1);
    assert_eq!(start.format, format(1280, 720));
    assert_eq!(start.video, video(1280, 720, 0)?);
    assert_eq!(start.writability, Writability::Writable);
    Ok(())
}

#[test]
fn the_run_stays_alive_across_stopped_writability_and_resumes() -> Result<(), VehicleVideoError> {
    let mut planner = described(800, 480)?;
    let first = started(&planner.follow_writability(Writability::Writable));
    assert!(first.is_some());

    assert_eq!(
        planner.follow_writability(Writability::Stopped),
        [RunChange::Forward(RunInput::Writability(
            Writability::Stopped
        ))]
    );
    assert_eq!(
        planner.follow_writability(Writability::CreditExhausted),
        [RunChange::Forward(RunInput::Writability(
            Writability::CreditExhausted
        ))]
    );
    assert_eq!(
        planner.follow_writability(Writability::Writable),
        [RunChange::Forward(RunInput::Writability(
            Writability::Writable
        ))]
    );
    Ok(())
}

#[test]
fn a_format_change_while_stopped_tears_down_the_run_and_waits_for_writability()
-> Result<(), VehicleVideoError> {
    let mut planner = described(800, 480)?;
    assert!(started(&planner.follow_writability(Writability::Writable)).is_some());
    assert_eq!(
        planner.follow_writability(Writability::Stopped),
        [RunChange::Forward(RunInput::Writability(
            Writability::Stopped
        ))]
    );

    assert_eq!(
        planner.follow_display(Ok(display(1280, 720, 0)?)),
        [RunChange::Stop]
    );
    let restarted = started(&planner.follow_writability(Writability::Writable));
    assert_eq!(restarted.map(|start| start.format), Some(format(1280, 720)));
    Ok(())
}

#[test]
fn a_running_run_follows_the_credit_of_the_vehicle() -> Result<(), VehicleVideoError> {
    let mut planner = described(800, 480)?;
    let _started = planner.follow_writability(Writability::Writable);

    assert_eq!(
        planner.follow_writability(Writability::CreditExhausted),
        [RunChange::Forward(RunInput::Writability(
            Writability::CreditExhausted
        ))]
    );
    Ok(())
}

#[test]
fn a_new_content_area_reaches_the_run_and_a_new_frame_size_restarts_it()
-> Result<(), VehicleVideoError> {
    let mut planner = described(1280, 720)?;
    let _started = planner.follow_writability(Writability::Writable);

    assert_eq!(
        planner.follow_display(Ok(display(1280, 720, 100)?)),
        [RunChange::Forward(RunInput::Video(video(1280, 720, 100)?))]
    );
    let changes = planner.follow_display(Ok(display(1920, 1080, 0)?));
    assert!(matches!(
        changes.as_slice(),
        [RunChange::Stop, RunChange::Start(_)]
    ));
    assert_eq!(
        started(&changes).map(|start| start.format),
        Some(format(1920, 1080))
    );
    Ok(())
}

#[test]
fn touches_reach_only_a_running_run() -> Result<(), VehicleVideoError> {
    let mut planner = described(800, 480)?;

    assert_eq!(planner.follow_touch(touch()), []);
    let _started = planner.follow_writability(Writability::Writable);
    assert_eq!(
        planner.follow_touch(touch()),
        [RunChange::Forward(RunInput::Touch(touch()))]
    );
    Ok(())
}

#[test]
fn a_vehicle_that_cannot_be_drawn_for_gets_no_run_and_the_reason_is_reported_once()
-> Result<(), VehicleVideoError> {
    let mut unnamed = RunPlanner::new();
    let _described = unnamed.follow_display(Ok(display(800, 480, 0)?));
    let mut unusable = RunPlanner::new();
    let _chosen = unusable.follow_codec(VideoCodec::H264Baseline);
    let _described = unusable.follow_display(Err(VehicleVideoError::EmptyFrame));

    assert_eq!(
        unnamed.follow_writability(Writability::Writable),
        [RunChange::CannotStart(Unstartable::NoCodec)]
    );
    assert_eq!(
        unusable.follow_writability(Writability::Writable),
        [RunChange::CannotStart(Unstartable::Display(
            VehicleVideoError::EmptyFrame
        ))]
    );
    assert_eq!(
        unusable.follow_writability(Writability::CreditExhausted),
        []
    );
    assert_eq!(unusable.follow_touch(touch()), []);
    Ok(())
}

#[test]
fn a_display_that_cannot_be_drawn_for_ends_the_run() -> Result<(), VehicleVideoError> {
    let mut planner = described(800, 480)?;
    let _started = planner.follow_writability(Writability::Writable);
    let error = VehicleVideoError::EmptyFrame;

    assert_eq!(
        planner.follow_display(Err(error)),
        [
            RunChange::Stop,
            RunChange::CannotStart(Unstartable::Display(error))
        ]
    );
    Ok(())
}

#[test]
fn a_corrected_display_starts_a_run_while_the_vehicle_still_can_receive_video()
-> Result<(), VehicleVideoError> {
    let mut planner = described(800, 480)?;
    let _started = planner.follow_writability(Writability::Writable);
    let _unusable = planner.follow_display(Err(VehicleVideoError::EmptyFrame));

    let changes = planner.follow_display(Ok(display(800, 480, 0)?));

    assert!(started(&changes).is_some());
    Ok(())
}

#[test]
fn a_codec_or_display_that_arrives_after_the_video_starts_the_run() -> Result<(), VehicleVideoError>
{
    let mut late_codec = RunPlanner::new();
    let _described = late_codec.follow_display(Ok(display(800, 480, 0)?));
    let _writable = late_codec.follow_writability(Writability::Writable);
    let mut late_display = RunPlanner::new();
    let _chosen = late_display.follow_codec(VideoCodec::H264Baseline);
    let _writable = late_display.follow_writability(Writability::Writable);

    assert!(started(&late_codec.follow_codec(VideoCodec::H264Baseline)).is_some());
    assert!(started(&late_display.follow_display(Ok(display(800, 480, 0)?))).is_some());
    Ok(())
}

#[test]
fn a_run_that_ended_is_replaced_by_the_next_change() -> Result<(), VehicleVideoError> {
    let mut planner = described(800, 480)?;
    let Some(first) = started(&planner.follow_writability(Writability::Writable)) else {
        panic!("no run started");
    };

    assert!(planner.run_failed(first.run));
    assert_eq!(planner.follow_touch(touch()), []);
    let changes = planner.follow_writability(Writability::CreditExhausted);

    let Some(second) = started(&changes) else {
        panic!("the failed run was not replaced: {changes:?}");
    };
    assert_ne!(second.run, first.run);
    Ok(())
}

#[test]
fn the_end_of_an_older_run_does_not_end_the_current_one() -> Result<(), VehicleVideoError> {
    let mut planner = described(800, 480)?;
    let Some(first) = started(&planner.follow_writability(Writability::Writable)) else {
        panic!("no run started");
    };
    let second = planner.follow_display(Ok(display(1280, 720, 0)?));
    assert!(started(&second).is_some());

    assert!(!planner.run_failed(first.run));
    assert_eq!(
        planner.follow_touch(touch()),
        [RunChange::Forward(RunInput::Touch(touch()))]
    );
    Ok(())
}

#[test]
fn the_end_of_the_session_stops_the_run() -> Result<(), VehicleVideoError> {
    let mut planner = described(800, 480)?;
    let _started = planner.follow_writability(Writability::Writable);

    assert_eq!(planner.follow_session_end(), [RunChange::Stop]);
    assert_eq!(planner.follow_session_end(), []);
    Ok(())
}

fn session(event: VideoEvent) -> DriverEvent {
    DriverEvent::Session(SessionEvent::new(event))
}

#[test]
fn the_events_of_the_driver_start_and_stop_the_run() -> Result<(), VehicleVideoError> {
    let mut planner = RunPlanner::new();
    assert_eq!(
        planner.follow(&DriverEvent::VideoCodec(VideoCodec::H264Baseline)),
        []
    );
    let _described = planner.follow_display(Ok(display(1280, 720, 0)?));

    let started = started(&planner.follow(&session(VideoEvent::WritabilityChanged(
        Writability::Writable,
    ))));

    assert_eq!(started.map(|start| start.format), Some(format(1280, 720)));
    assert_eq!(
        planner.follow(&DriverEvent::Session(SessionEvent::new(
            SessionEnd::LocalRequest
        ))),
        [RunChange::Stop]
    );
    Ok(())
}

#[test]
fn a_lost_video_packet_changes_no_run() -> Result<(), VehicleVideoError> {
    let mut planner = described(800, 480)?;
    let _started = planner.follow_writability(Writability::Writable);

    assert_eq!(
        planner.follow(&session(VideoEvent::PacketNotSent(
            Writability::CreditExhausted
        ))),
        []
    );
    Ok(())
}

#[test]
fn the_display_is_the_newest_one_that_the_vehicle_screen_can_be_drawn_for()
-> Result<(), VehicleVideoError> {
    let mut planner = RunPlanner::new();
    assert_eq!(planner.display(), None);

    let _described = planner.follow_display(Ok(display(800, 480, 0)?));
    assert_eq!(planner.display(), Some(display(800, 480, 0)?));

    let _unusable = planner.follow_display(Err(VehicleVideoError::EmptyFrame));
    assert_eq!(planner.display(), None);
    Ok(())
}

#[test]
fn a_vehicle_whose_pixels_are_not_square_gets_a_run_with_its_video() -> Result<(), VehicleVideoError>
{
    for pixel_aspect_ratio in [1.5, 0.8] {
        let video = video_with_pixels(1280, 720, 0, pixel_aspect_ratio)?;
        let mut planner = RunPlanner::new();
        let _chosen = planner.follow_codec(VideoCodec::H264Baseline);
        let _described = planner.follow_display(Ok(VehicleDisplay {
            video: video.clone(),
            frames_per_second: SIXTY,
        }));

        let start = started(&planner.follow_writability(Writability::Writable));

        assert_eq!(start.map(|start| start.video), Some(video));
    }
    Ok(())
}

fn key(key: Key, down: bool, bound: bool) -> KeyEvent {
    KeyEvent {
        key,
        down,
        long_press: None,
        bound,
    }
}

#[test]
fn the_shell_keys_of_the_vehicle_reach_only_a_running_run_once_they_are_released()
-> Result<(), VehicleVideoError> {
    for (pressed, shell_key) in [
        (Key::Back, ShellKey::Back),
        (Key::NowPlaying, ShellKey::NowPlaying),
    ] {
        let mut planner = described(1280, 720)?;
        let released = key(pressed, false, true);
        assert_eq!(planner.follow_key(released), []);

        let _started = planner.follow_writability(Writability::Writable);

        assert_eq!(
            planner.follow_key(released),
            [RunChange::Forward(RunInput::Key(shell_key))]
        );
        assert_eq!(planner.follow_key(key(pressed, true, true)), []);
        assert_eq!(planner.follow_key(key(pressed, false, false)), []);
    }
    Ok(())
}

#[test]
fn media_and_other_keys_do_not_reach_the_run() -> Result<(), VehicleVideoError> {
    let mut planner = described(1280, 720)?;
    let _started = planner.follow_writability(Writability::Writable);

    for other in [Key::Media(MediaAction::PlayPause), Key::Other(23)] {
        assert_eq!(planner.follow_key(key(other, false, true)), []);
    }
    Ok(())
}

#[test]
fn the_back_key_arrives_as_an_input_event_of_the_session() -> Result<(), VehicleVideoError> {
    let mut planner = described(1280, 720)?;
    let _started = planner.follow_writability(Writability::Writable);

    let changes = planner.follow(&DriverEvent::Session(SessionEvent::new(InputEvent::Key(
        key(Key::Back, false, true),
    ))));

    assert_eq!(changes, [RunChange::Forward(RunInput::Key(ShellKey::Back))]);
    Ok(())
}
