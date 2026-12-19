// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::convert::Infallible;
use std::num::NonZeroU32;
use std::time::Duration;

use librehup_aap_media::{VideoCommand, Writability};
use librehup_vehicle_video::{
    EncodedOutput, Flow, FrameDemand, FrameSchedule, KeyFrameReason, Next, RunLoop, RunPort, Sent,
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

#[derive(Default)]
struct RecordingPort {
    calls: Vec<Call>,
}

impl RunPort for RecordingPort {
    type Error = Infallible;

    fn send(&mut self, command: VideoCommand) -> Result<Sent, Infallible> {
        self.calls.push(Call::Sent(command));
        Ok(Sent::Writability(Writability::Writable))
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

fn configuration(tag: u8) -> EncodedOutput {
    EncodedOutput {
        command: VideoCommand::CodecConfiguration { bytes: vec![tag] },
        key_frame: false,
    }
}

fn frame(seconds: u64, key_frame: bool, tag: u8) -> EncodedOutput {
    EncodedOutput {
        command: VideoCommand::Frame {
            timestamp: Duration::from_secs(seconds),
            bytes: vec![tag],
        },
        key_frame,
    }
}

#[test]
fn encoder_lost_pauses_drawing_and_discards_pending_output_and_configuration()
-> Result<(), TimelineExhausted> {
    let mut rules = run_loop(Writability::Writable)?;
    let mut port = RecordingPort::default();

    assert_eq!(rules.encoded(configuration(1), &mut port), Ok(()));
    assert_eq!(rules.encoded(frame(1, true, 10), &mut port), Ok(()));
    assert_eq!(rules.deliver(&mut port), Ok(Flow::Continue));
    port.calls.clear();

    rules.set_writability(Writability::CreditExhausted);
    assert_eq!(rules.encoded(frame(2, false, 11), &mut port), Ok(()));

    rules.encoder_lost();
    rules.set_writability(Writability::Writable);
    assert_eq!(rules.next(Duration::from_secs(1))?, Next::WaitForMessage);
    assert_eq!(rules.deliver(&mut port), Ok(Flow::Continue));
    assert_eq!(port.calls, Vec::<Call>::new());

    rules.set_writability(Writability::Stopped);
    rules.set_writability(Writability::Writable);
    assert_eq!(rules.deliver(&mut port), Ok(Flow::Continue));
    assert_eq!(port.calls, Vec::<Call>::new());
    assert_eq!(rules.next(Duration::from_secs(1))?, Next::WaitForMessage);
    Ok(())
}

#[test]
fn encoder_lost_cancels_pending_resume_key_frame_request() -> Result<(), TimelineExhausted> {
    let mut rules = run_loop(Writability::Stopped)?;
    let mut port = RecordingPort::default();

    rules.set_writability(Writability::Writable);
    rules.encoder_lost();

    assert_eq!(rules.deliver(&mut port), Ok(Flow::Continue));
    assert_eq!(port.calls, Vec::<Call>::new());
    assert_eq!(rules.next(Duration::from_secs(1))?, Next::WaitForMessage);
    Ok(())
}

#[test]
fn encoder_restored_resumes_drawing_immediately_and_sends_fresh_configuration_and_frames()
-> Result<(), TimelineExhausted> {
    let mut rules = run_loop(Writability::Writable)?;
    let mut port = RecordingPort::default();

    assert!(rules.draw(Duration::from_millis(20), &mut port).is_ok());
    assert_eq!(rules.encoded(configuration(1), &mut port), Ok(()));
    assert_eq!(rules.encoded(frame(1, true, 10), &mut port), Ok(()));
    assert_eq!(rules.deliver(&mut port), Ok(Flow::Continue));
    port.calls.clear();

    rules.encoder_lost();
    rules.set_frame_demand(FrameDemand::Idle);
    assert_eq!(rules.next(Duration::from_millis(21))?, Next::WaitForMessage);

    rules.encoder_restored();
    assert_eq!(rules.frame_demand(), FrameDemand::Idle);
    assert_eq!(rules.next(Duration::from_millis(21))?, Next::WaitForMessage);

    rules.set_frame_demand(FrameDemand::Wanted);
    assert_eq!(rules.next(Duration::from_millis(21))?, Next::DrawNow);
    assert!(rules.draw(Duration::from_millis(21), &mut port).is_ok());
    assert!(matches!(
        port.calls.as_slice(),
        [Call::Drawn { at }] if *at > Duration::from_millis(20)
    ));
    port.calls.clear();

    let fresh_config = configuration(2);
    let fresh_key = frame(2, true, 20);
    let fresh_delta = frame(3, false, 21);
    assert_eq!(rules.encoded(fresh_config.clone(), &mut port), Ok(()));
    assert_eq!(rules.encoded(fresh_key.clone(), &mut port), Ok(()));
    assert_eq!(rules.encoded(fresh_delta.clone(), &mut port), Ok(()));
    assert_eq!(rules.deliver(&mut port), Ok(Flow::Continue));
    assert_eq!(
        port.calls,
        [
            Call::Sent(fresh_config.command),
            Call::Sent(fresh_key.command),
            Call::Sent(fresh_delta.command),
        ]
    );
    Ok(())
}

#[test]
fn encoder_restored_while_stopped_stays_quiet_until_writable() -> Result<(), TimelineExhausted> {
    let mut rules = run_loop(Writability::Writable)?;
    let mut port = RecordingPort::default();

    rules.encoder_lost();
    rules.set_writability(Writability::Stopped);
    rules.encoder_restored();

    assert_eq!(rules.deliver(&mut port), Ok(Flow::Continue));
    assert_eq!(port.calls, Vec::<Call>::new());
    assert_eq!(rules.next(Duration::from_secs(1))?, Next::WaitForMessage);

    rules.set_writability(Writability::Writable);
    assert_eq!(rules.deliver(&mut port), Ok(Flow::Continue));
    assert_eq!(
        port.calls,
        [
            Call::KeyFrameRequested(KeyFrameReason::Resume),
            Call::RedrawRequested,
        ]
    );
    assert_eq!(rules.next(Duration::from_millis(5))?, Next::DrawNow);
    Ok(())
}

#[test]
fn writability_resume_while_encoder_lost_draws_once_encoder_restored()
-> Result<(), TimelineExhausted> {
    let mut rules = run_loop(Writability::Stopped)?;
    let mut port = RecordingPort::default();

    rules.encoder_lost();
    rules.set_writability(Writability::Writable);
    assert_eq!(rules.deliver(&mut port), Ok(Flow::Continue));
    assert_eq!(port.calls, Vec::<Call>::new());
    assert_eq!(rules.next(Duration::from_secs(1))?, Next::WaitForMessage);

    rules.encoder_restored();
    assert_eq!(rules.deliver(&mut port), Ok(Flow::Continue));
    assert_eq!(port.calls, Vec::<Call>::new());
    assert_eq!(rules.next(Duration::from_millis(5))?, Next::DrawNow);
    Ok(())
}

#[test]
fn encoder_restored_while_credit_exhausted_waits_for_credit_then_draws()
-> Result<(), TimelineExhausted> {
    let mut rules = run_loop(Writability::CreditExhausted)?;

    rules.encoder_lost();
    rules.encoder_restored();
    assert_eq!(rules.next(Duration::from_secs(1))?, Next::WaitForMessage);

    rules.set_writability(Writability::Writable);
    assert_eq!(rules.next(Duration::from_millis(5))?, Next::DrawNow);
    Ok(())
}

#[test]
fn encoder_lost_clears_cached_configuration_before_stopped_restore_resume()
-> Result<(), TimelineExhausted> {
    let mut rules = run_loop(Writability::Writable)?;
    let mut port = RecordingPort::default();

    assert_eq!(rules.encoded(configuration(1), &mut port), Ok(()));
    assert_eq!(rules.encoded(frame(1, true, 10), &mut port), Ok(()));
    assert_eq!(rules.deliver(&mut port), Ok(Flow::Continue));
    port.calls.clear();

    rules.encoder_lost();
    rules.set_writability(Writability::Stopped);
    rules.encoder_restored();
    rules.set_writability(Writability::Writable);

    assert_eq!(rules.deliver(&mut port), Ok(Flow::Continue));
    assert_eq!(
        port.calls,
        [
            Call::KeyFrameRequested(KeyFrameReason::Resume),
            Call::RedrawRequested,
        ]
    );
    Ok(())
}
