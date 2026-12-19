// SPDX-License-Identifier: GPL-3.0-only
use std::convert::Infallible;
use std::num::NonZeroU32;
use std::time::Duration;

use librehup_aap_media::{VideoCommand, Writability};
use librehup_vehicle_video::{
    DrawError, EncodedOutput, Flow, FrameSchedule, KeyFrameReason, Next, RunLoop, RunPort, Sent,
    TimelineExhausted,
};

const SIXTY: NonZeroU32 = NonZeroU32::MIN.saturating_add(59);
const KEY_FRAME_INTERVAL: Duration = Duration::from_secs(5);

#[derive(Debug, Eq, PartialEq)]
enum Call {
    Sent(VideoCommand),
    Drawn { at: Duration },
    KeyFrameRequested(KeyFrameReason),
    RedrawRequested,
}

struct Port {
    replies: Vec<Sent>,
    calls: Vec<Call>,
}

impl Port {
    fn replying(replies: &[Sent]) -> Self {
        Self {
            replies: replies.iter().rev().copied().collect(),
            calls: Vec::new(),
        }
    }

    fn sent(&self) -> Vec<&VideoCommand> {
        self.calls
            .iter()
            .filter_map(|call| match call {
                Call::Sent(command) => Some(command),
                Call::Drawn { .. } | Call::KeyFrameRequested(_) | Call::RedrawRequested => None,
            })
            .collect()
    }
}

impl RunPort for Port {
    type Error = Infallible;

    fn send(&mut self, command: VideoCommand) -> Result<Sent, Infallible> {
        self.calls.push(Call::Sent(command));
        Ok(self
            .replies
            .pop()
            .unwrap_or(Sent::Writability(Writability::Writable)))
    }

    fn draw(&mut self, at: Duration) -> Result<(), Infallible> {
        self.calls.push(Call::Drawn { at });
        Ok(())
    }

    fn request_key_frame(&mut self, reason: KeyFrameReason) -> Result<(), Infallible> {
        self.calls.push(Call::KeyFrameRequested(reason));
        Ok(())
    }

    fn request_redraw(&mut self) {
        self.calls.push(Call::RedrawRequested);
    }
}

fn run_loop(writability: Writability) -> Result<RunLoop, TimelineExhausted> {
    Ok(RunLoop::new(
        FrameSchedule::new(SIXTY, Duration::ZERO)?,
        writability,
        KEY_FRAME_INTERVAL,
    ))
}

fn configuration() -> EncodedOutput {
    EncodedOutput {
        command: VideoCommand::CodecConfiguration { bytes: vec![0] },
        key_frame: false,
    }
}

fn frame(seconds: u64, key_frame: bool) -> EncodedOutput {
    EncodedOutput {
        command: VideoCommand::Frame {
            timestamp: Duration::from_secs(seconds),
            bytes: vec![u8::from(key_frame)],
        },
        key_frame,
    }
}

fn open() -> Sent {
    Sent::Writability(Writability::Writable)
}

fn full() -> Sent {
    Sent::Writability(Writability::CreditExhausted)
}

#[test]
fn nothing_is_sent_past_the_credit_window_that_a_send_used_up() -> Result<(), TimelineExhausted> {
    let mut rules = run_loop(Writability::Writable)?;
    let mut port = Port::replying(&[open(), full()]);
    for output in [configuration(), frame(1, true), frame(2, false)] {
        let _queued = rules.encoded(output, &mut port);
    }

    assert_eq!(rules.deliver(&mut port), Ok(Flow::Continue));

    assert_eq!(port.sent().len(), 2);
    rules.set_writability(Writability::Writable);
    assert_eq!(rules.deliver(&mut port), Ok(Flow::Continue));
    assert_eq!(
        port.sent(),
        [
            &configuration().command,
            &frame(1, true).command,
            &frame(2, false).command
        ]
    );
    Ok(())
}

#[test]
fn the_configuration_is_sent_before_the_frames_that_need_it() -> Result<(), TimelineExhausted> {
    let mut rules = run_loop(Writability::CreditExhausted)?;
    let mut port = Port::replying(&[]);
    for output in [configuration(), frame(1, true)] {
        let _queued = rules.encoded(output, &mut port);
    }

    assert_eq!(rules.deliver(&mut port), Ok(Flow::Continue));
    assert_eq!(port.sent(), Vec::<&VideoCommand>::new());
    rules.set_writability(Writability::Writable);
    assert_eq!(rules.deliver(&mut port), Ok(Flow::Continue));

    assert_eq!(
        port.sent(),
        [&configuration().command, &frame(1, true).command]
    );
    Ok(())
}

#[test]
fn a_session_that_ended_finishes_the_run_without_a_failure() -> Result<(), TimelineExhausted> {
    let mut rules = run_loop(Writability::Writable)?;
    let mut port = Port::replying(&[Sent::SessionEnded]);
    let _queued = rules.encoded(frame(1, true), &mut port);
    let _queued = rules.encoded(frame(2, false), &mut port);

    assert_eq!(rules.deliver(&mut port), Ok(Flow::Finish));

    assert_eq!(port.sent().len(), 1);
    Ok(())
}

#[test]
fn a_frame_is_drawn_when_it_is_due_and_the_vehicle_can_receive_video()
-> Result<(), TimelineExhausted> {
    let rules = run_loop(Writability::Writable)?;
    let due = FrameSchedule::new(SIXTY, Duration::ZERO)?.next_timestamp()?;

    assert_eq!(rules.next(due)?, Next::DrawNow);
    assert_eq!(
        rules.next(due.saturating_sub(Duration::from_millis(10)))?,
        Next::DrawAfter(Duration::from_millis(10))
    );
    Ok(())
}

#[test]
fn no_frame_is_drawn_while_the_vehicle_can_receive_no_video() -> Result<(), TimelineExhausted> {
    for writability in [Writability::CreditExhausted, Writability::Stopped] {
        let rules = run_loop(writability)?;

        assert_eq!(rules.next(Duration::from_secs(1))?, Next::WaitForMessage);
    }
    Ok(())
}

#[test]
fn no_frame_is_drawn_while_encoded_output_waits() -> Result<(), TimelineExhausted> {
    let mut rules = run_loop(Writability::Writable)?;
    let mut port = Port::replying(&[]);
    let _queued = rules.encoded(frame(1, true), &mut port);

    assert_eq!(rules.next(Duration::from_secs(1))?, Next::WaitForMessage);
    assert_eq!(rules.deliver(&mut port), Ok(Flow::Continue));
    assert_eq!(rules.next(Duration::from_secs(1))?, Next::DrawNow);
    Ok(())
}

#[test]
fn drawn_frames_have_rising_timestamps_on_the_timeline_of_the_stream() -> Result<(), String> {
    let mut rules = run_loop(Writability::Writable).map_err(|error| error.to_string())?;
    let mut port = Port::replying(&[]);

    for milliseconds in [20, 40, 41, 500] {
        rules
            .draw(Duration::from_millis(milliseconds), &mut port)
            .map_err(|error| error.to_string())?;
    }

    let drawn: Vec<Duration> = port
        .calls
        .iter()
        .filter_map(|call| match call {
            Call::Drawn { at } => Some(*at),
            Call::Sent(_) | Call::KeyFrameRequested(_) | Call::RedrawRequested => None,
        })
        .collect();
    assert_eq!(drawn.len(), 4);
    assert!(drawn.windows(2).all(|pair| pair[0] < pair[1]));
    assert!(
        drawn
            .last()
            .is_some_and(|last| *last <= Duration::from_millis(500))
    );
    Ok(())
}

#[test]
fn a_timeline_without_room_stops_the_drawing() -> Result<(), TimelineExhausted> {
    let mut rules = RunLoop::new(
        FrameSchedule::new(SIXTY, Duration::from_secs(1))?,
        Writability::Writable,
        KEY_FRAME_INTERVAL,
    );
    let mut port = Port::replying(&[]);

    assert!(matches!(
        rules.draw(Duration::MAX, &mut port),
        Err(DrawError::Timeline(TimelineExhausted))
    ));
    assert_eq!(port.calls, Vec::<Call>::new());
    Ok(())
}

#[test]
fn a_key_frame_is_requested_once_the_interval_passed_without_one() -> Result<(), TimelineExhausted>
{
    let mut rules = run_loop(Writability::Stopped)?;
    let mut port = Port::replying(&[]);

    for output in [
        frame(1, true),
        frame(5, false),
        frame(6, false),
        frame(7, false),
        frame(11, false),
    ] {
        let _queued = rules.encoded(output, &mut port);
    }

    let requests = port
        .calls
        .iter()
        .filter(|call| **call == Call::KeyFrameRequested(KeyFrameReason::Periodic))
        .count();
    assert_eq!(requests, 2);
    Ok(())
}

#[test]
fn a_key_frame_from_the_encoder_restarts_the_interval() -> Result<(), TimelineExhausted> {
    let mut rules = run_loop(Writability::Stopped)?;
    let mut port = Port::replying(&[]);

    for output in [
        frame(0, true),
        frame(4, false),
        frame(5, true),
        frame(9, false),
    ] {
        let _queued = rules.encoded(output, &mut port);
    }
    assert_eq!(port.calls, Vec::<Call>::new());

    let _queued = rules.encoded(frame(10, false), &mut port);
    assert_eq!(
        port.calls,
        [Call::KeyFrameRequested(KeyFrameReason::Periodic)]
    );
    Ok(())
}

#[test]
fn nothing_is_requested_before_the_first_key_frame_arrived() -> Result<(), TimelineExhausted> {
    let mut rules = run_loop(Writability::Stopped)?;
    let mut port = Port::replying(&[]);

    let _queued = rules.encoded(configuration(), &mut port);
    let _queued = rules.encoded(frame(60, false), &mut port);

    assert_eq!(port.calls, Vec::<Call>::new());
    Ok(())
}

#[test]
fn resuming_from_stopped_requests_a_key_frame_and_reemits_cached_codec_configuration()
-> Result<(), TimelineExhausted> {
    let mut rules = run_loop(Writability::Writable)?;
    let mut port = Port::replying(&[]);

    assert_eq!(rules.encoded(configuration(), &mut port), Ok(()));
    assert_eq!(rules.encoded(frame(1, true), &mut port), Ok(()));
    assert_eq!(rules.deliver(&mut port), Ok(Flow::Continue));
    port.calls.clear();

    rules.set_writability(Writability::Stopped);
    assert_eq!(rules.next(Duration::from_secs(1))?, Next::WaitForMessage);
    assert_eq!(rules.deliver(&mut port), Ok(Flow::Continue));
    assert_eq!(port.calls, Vec::<Call>::new());

    rules.set_writability(Writability::CreditExhausted);
    assert_eq!(rules.deliver(&mut port), Ok(Flow::Continue));
    assert_eq!(
        port.calls,
        [
            Call::KeyFrameRequested(KeyFrameReason::Resume),
            Call::RedrawRequested,
        ]
    );

    rules.set_writability(Writability::Writable);
    assert_eq!(rules.deliver(&mut port), Ok(Flow::Continue));
    assert_eq!(
        port.calls,
        [
            Call::KeyFrameRequested(KeyFrameReason::Resume),
            Call::RedrawRequested,
            Call::Sent(configuration().command),
        ]
    );

    assert_eq!(rules.deliver(&mut port), Ok(Flow::Continue));
    assert_eq!(
        port.calls,
        [
            Call::KeyFrameRequested(KeyFrameReason::Resume),
            Call::RedrawRequested,
            Call::Sent(configuration().command),
        ]
    );
    Ok(())
}

#[test]
fn resuming_from_stopped_discards_stale_frames_and_draws_immediately()
-> Result<(), TimelineExhausted> {
    let mut rules = run_loop(Writability::Writable)?;
    let mut port = Port::replying(&[]);

    assert_eq!(rules.encoded(configuration(), &mut port), Ok(()));
    assert_eq!(rules.encoded(frame(1, true), &mut port), Ok(()));
    assert_eq!(rules.deliver(&mut port), Ok(Flow::Continue));
    assert!(rules.draw(Duration::from_millis(20), &mut port).is_ok());
    port.calls.clear();

    rules.set_writability(Writability::CreditExhausted);
    assert_eq!(rules.encoded(frame(2, false), &mut port), Ok(()));
    rules.set_writability(Writability::Stopped);
    assert_eq!(rules.encoded(frame(3, false), &mut port), Ok(()));

    rules.set_writability(Writability::Writable);
    assert_eq!(rules.deliver(&mut port), Ok(Flow::Continue));
    assert_eq!(
        port.calls,
        [
            Call::KeyFrameRequested(KeyFrameReason::Resume),
            Call::RedrawRequested,
            Call::Sent(configuration().command),
        ]
    );
    assert_eq!(rules.next(Duration::from_millis(21))?, Next::DrawNow);
    assert!(rules.draw(Duration::from_millis(21), &mut port).is_ok());
    assert!(matches!(
        port.calls.last(),
        Some(Call::Drawn { at }) if *at > Duration::from_millis(20)
    ));
    Ok(())
}
