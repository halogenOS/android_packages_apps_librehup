// SPDX-License-Identifier: GPL-3.0-only
use std::num::NonZeroU32;
use std::time::Duration;

use librehup_vehicle_video::{FrameSchedule, TimelineExhausted};

const SIXTY: NonZeroU32 = NonZeroU32::MIN.saturating_add(59);
const SIXTY_FRAME_INTERVAL: Duration = Duration::from_nanos(16_666_666);

fn milliseconds(count: u64) -> Duration {
    Duration::from_millis(count)
}

fn schedule(elapsed: Duration) -> Result<FrameSchedule, TimelineExhausted> {
    FrameSchedule::new(SIXTY, elapsed)
}

#[test]
fn the_first_frame_is_the_first_slot_after_the_stream_so_far() -> Result<(), TimelineExhausted> {
    assert_eq!(
        schedule(Duration::ZERO)?.next_timestamp()?,
        SIXTY_FRAME_INTERVAL
    );
    assert_eq!(
        schedule(milliseconds(20))?.next_timestamp()?,
        SIXTY_FRAME_INTERVAL * 2
    );
    assert_eq!(
        schedule(SIXTY_FRAME_INTERVAL * 2)?.next_timestamp()?,
        SIXTY_FRAME_INTERVAL * 3
    );
    Ok(())
}

#[test]
fn timestamps_of_a_follow_up_run_continue_after_the_run_before() -> Result<(), TimelineExhausted> {
    let mut first = schedule(Duration::ZERO)?;
    let last = first.begin_frame(milliseconds(500))?;

    let mut second = schedule(milliseconds(700))?;

    assert!(second.begin_frame(milliseconds(700))? > last);
    Ok(())
}

#[test]
fn frames_between_a_late_frame_are_skipped_not_made_up() -> Result<(), TimelineExhausted> {
    let mut frames = schedule(Duration::ZERO)?;
    let first = frames.begin_frame(Duration::ZERO)?;

    let late = frames.begin_frame(milliseconds(1_000))?;

    assert!(late <= milliseconds(1_000));
    assert!(milliseconds(1_000).saturating_sub(late) < SIXTY_FRAME_INTERVAL);
    assert_eq!(frames.next_timestamp()?, late + SIXTY_FRAME_INTERVAL);
    assert!(late > first);
    Ok(())
}

#[test]
fn timestamps_rise_with_every_frame_even_when_frames_start_early() -> Result<(), TimelineExhausted>
{
    let mut frames = schedule(Duration::ZERO)?;
    let mut previous = Duration::ZERO;

    for _ in 0..5 {
        let timestamp = frames.begin_frame(Duration::ZERO)?;
        assert!(timestamp > previous);
        previous = timestamp;
    }
    Ok(())
}

#[test]
fn a_timeline_without_room_for_the_next_frame_is_an_error() {
    assert_eq!(
        FrameSchedule::new(SIXTY, Duration::MAX).err(),
        Some(TimelineExhausted)
    );
}

#[test]
fn schedule_interval_matches_frame_spacing() -> Result<(), TimelineExhausted> {
    let mut frames = schedule(Duration::ZERO)?;
    assert_eq!(frames.interval(), SIXTY_FRAME_INTERVAL);
    let first = frames.begin_frame(Duration::ZERO)?;
    let second = frames.begin_frame(first)?;
    assert_eq!(second.saturating_sub(first), frames.interval());
    Ok(())
}
