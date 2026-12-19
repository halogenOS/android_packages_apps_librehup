// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::convert::Infallible;
use std::num::NonZeroU32;
use std::time::Duration;

use librehup_aap_media::{VideoCommand, Writability};
use librehup_vehicle_video::{
    Flow, FrameDemand, FrameSchedule, KeyFrameReason, Next, RunLoop, RunPort, Sent,
    TimelineExhausted,
};

const SIXTY: NonZeroU32 = NonZeroU32::MIN.saturating_add(59);
const KEY_FRAME_INTERVAL: Duration = Duration::from_secs(5);

struct RecordingPort {
    drawn: Vec<Duration>,
    key_frames: Vec<KeyFrameReason>,
    redraws: usize,
}

impl RecordingPort {
    const fn new() -> Self {
        Self {
            drawn: Vec::new(),
            key_frames: Vec::new(),
            redraws: 0,
        }
    }
}

impl RunPort for RecordingPort {
    type Error = Infallible;

    fn send(&mut self, _command: VideoCommand) -> Result<Sent, Infallible> {
        Ok(Sent::Writability(Writability::Writable))
    }

    fn draw(&mut self, at: Duration) -> Result<(), Infallible> {
        self.drawn.push(at);
        Ok(())
    }

    fn request_key_frame(&mut self, reason: KeyFrameReason) -> Result<(), Infallible> {
        self.key_frames.push(reason);
        Ok(())
    }

    fn request_redraw(&mut self) {
        self.redraws = self.redraws.saturating_add(1);
    }
}

fn writable_loop() -> Result<RunLoop, TimelineExhausted> {
    Ok(RunLoop::new(
        FrameSchedule::new(SIXTY, Duration::ZERO)?,
        Writability::Writable,
        KEY_FRAME_INTERVAL,
    ))
}

#[test]
fn idle_frame_demand_pauses_drawing_until_frames_are_wanted_again() -> Result<(), TimelineExhausted>
{
    let mut rules = writable_loop()?;
    let due = FrameSchedule::new(SIXTY, Duration::ZERO)?.next_timestamp()?;

    assert_eq!(rules.frame_demand(), FrameDemand::Wanted);
    assert_eq!(rules.next(due)?, Next::DrawNow);

    rules.set_frame_demand(FrameDemand::Idle);
    assert_eq!(rules.frame_demand(), FrameDemand::Idle);
    assert_eq!(rules.next(Duration::from_secs(1))?, Next::WaitForMessage);

    rules.set_frame_demand(FrameDemand::Wanted);
    assert_eq!(rules.next(due)?, Next::DrawNow);
    assert_eq!(
        rules.next(due.saturating_sub(Duration::from_millis(5)))?,
        Next::DrawAfter(Duration::from_millis(5))
    );
    Ok(())
}

#[test]
fn resuming_from_stopped_while_idle_requests_redraw_then_draws_when_wanted()
-> Result<(), TimelineExhausted> {
    let mut rules = writable_loop()?;
    let mut port = RecordingPort::new();
    rules.set_frame_demand(FrameDemand::Idle);

    rules.set_writability(Writability::Stopped);
    rules.set_writability(Writability::Writable);
    assert_eq!(rules.deliver(&mut port), Ok(Flow::Continue));
    assert_eq!(port.key_frames, [KeyFrameReason::Resume]);
    assert_eq!(port.redraws, 1);

    assert_eq!(rules.next(Duration::from_millis(10))?, Next::WaitForMessage);

    rules.set_frame_demand(FrameDemand::Wanted);
    assert_eq!(rules.next(Duration::from_millis(10))?, Next::DrawNow);
    assert!(rules.draw(Duration::from_millis(10), &mut port).is_ok());
    assert_eq!(port.drawn.len(), 1);

    rules.set_frame_demand(FrameDemand::Idle);
    assert_eq!(rules.next(Duration::from_secs(1))?, Next::WaitForMessage);
    Ok(())
}

#[test]
fn wanted_frame_demand_still_waits_while_credit_is_exhausted() -> Result<(), TimelineExhausted> {
    let mut rules = writable_loop()?;
    rules.set_writability(Writability::CreditExhausted);
    rules.set_frame_demand(FrameDemand::Wanted);

    assert_eq!(rules.next(Duration::from_secs(1))?, Next::WaitForMessage);

    rules.set_writability(Writability::Writable);
    assert_eq!(rules.next(Duration::from_secs(1))?, Next::DrawNow);
    Ok(())
}
