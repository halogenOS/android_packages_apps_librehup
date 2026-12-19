// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::convert::Infallible;
use std::num::NonZeroU32;
use std::time::Duration;

use librehup_aap_media::{VideoCommand, Writability};
use librehup_vehicle_video::{
    EncodedOutput, Flow, FrameSchedule, KeyFrameReason, RunLoop, RunPort, Sent,
    StartupFrameEncoder, StartupFrameOutcome, StartupFrameSink, TimelineExhausted,
    emit_startup_frame,
};

const SIXTY: NonZeroU32 = NonZeroU32::MIN.saturating_add(59);
const KEY_FRAME_INTERVAL: Duration = Duration::from_secs(5);

struct StubEncoder {
    result: Result<Vec<EncodedOutput>, &'static str>,
    called_with: Option<Duration>,
}

impl StubEncoder {
    fn producing(outputs: Vec<EncodedOutput>) -> Self {
        Self {
            result: Ok(outputs),
            called_with: None,
        }
    }

    fn failing(message: &'static str) -> Self {
        Self {
            result: Err(message),
            called_with: None,
        }
    }
}

impl StartupFrameEncoder for StubEncoder {
    type Error = &'static str;

    fn encode_startup_frame(
        &mut self,
        timestamp: Duration,
    ) -> Result<Vec<EncodedOutput>, Self::Error> {
        self.called_with = Some(timestamp);
        self.result.clone()
    }
}

struct StubSink {
    replies: Vec<Sent>,
    sent: Vec<VideoCommand>,
}

impl StubSink {
    fn replying(replies: &[Sent]) -> Self {
        Self {
            replies: replies.iter().rev().copied().collect(),
            sent: Vec::new(),
        }
    }
}

impl StartupFrameSink for StubSink {
    type Error = Infallible;

    fn send(&mut self, command: VideoCommand) -> Result<Sent, Self::Error> {
        self.sent.push(command);
        Ok(self
            .replies
            .pop()
            .unwrap_or(Sent::Writability(Writability::Writable)))
    }
}

#[derive(Default)]
struct StubRunPort {
    sent: Vec<VideoCommand>,
    key_frame_requests: Vec<KeyFrameReason>,
    redraw_requests: usize,
}

impl RunPort for StubRunPort {
    type Error = Infallible;

    fn send(&mut self, command: VideoCommand) -> Result<Sent, Self::Error> {
        self.sent.push(command);
        Ok(Sent::Writability(Writability::Writable))
    }

    fn draw(&mut self, _at: Duration) -> Result<(), Self::Error> {
        Ok(())
    }

    fn request_key_frame(&mut self, reason: KeyFrameReason) -> Result<(), Self::Error> {
        self.key_frame_requests.push(reason);
        Ok(())
    }

    fn request_redraw(&mut self) {
        self.redraw_requests = self.redraw_requests.saturating_add(1);
    }
}

fn startup_packets(timestamp: Duration) -> Vec<EncodedOutput> {
    vec![
        EncodedOutput {
            command: VideoCommand::CodecConfiguration {
                bytes: vec![0, 0, 0, 1, 0x67, 0x42],
            },
            key_frame: false,
        },
        EncodedOutput {
            command: VideoCommand::Frame {
                timestamp,
                bytes: vec![0, 0, 0, 1, 0x65, 0x88],
            },
            key_frame: true,
        },
    ]
}

fn live_encoder_packets(timestamp: Duration) -> [EncodedOutput; 2] {
    [
        EncodedOutput {
            command: VideoCommand::CodecConfiguration {
                bytes: vec![0, 0, 0, 1, 0x67, 0x64, 0x00, 0x28],
            },
            key_frame: false,
        },
        EncodedOutput {
            command: VideoCommand::Frame {
                timestamp,
                bytes: vec![0, 0, 0, 1, 0x65, 0x99],
            },
            key_frame: true,
        },
    ]
}

#[test]
fn emits_codec_configuration_and_key_frame_in_order_when_writable() {
    let ts = Duration::from_millis(16);
    let packets = startup_packets(ts);
    let mut encoder = StubEncoder::producing(packets.clone());
    let mut sink = StubSink::replying(&[]);

    let outcome = emit_startup_frame(Writability::Writable, ts, &mut encoder, &mut sink);

    assert_eq!(encoder.called_with, Some(ts));
    assert_eq!(
        outcome,
        Ok(StartupFrameOutcome::Emitted {
            sent_packets: 2,
            writability: Writability::Writable,
            pending: Vec::new(),
        })
    );
    assert_eq!(
        sink.sent,
        [packets[0].command.clone(), packets[1].command.clone()]
    );
}

#[test]
fn encoding_failure_falls_back_cleanly_without_sending_anything() {
    let ts = Duration::from_millis(16);
    let mut encoder = StubEncoder::failing("encoder unavailable");
    let mut sink = StubSink::replying(&[]);

    let outcome = emit_startup_frame(Writability::Writable, ts, &mut encoder, &mut sink);

    assert_eq!(
        outcome,
        Ok(StartupFrameOutcome::FailedToEncode("encoder unavailable"))
    );
    assert_eq!(sink.sent, Vec::new());
}

#[test]
fn skips_encoding_completely_when_video_stream_is_stopped() {
    let ts = Duration::from_millis(16);
    let mut encoder = StubEncoder::producing(startup_packets(ts));
    let mut sink = StubSink::replying(&[]);

    let outcome = emit_startup_frame(Writability::Stopped, ts, &mut encoder, &mut sink);

    assert_eq!(outcome, Ok(StartupFrameOutcome::Skipped));
    assert_eq!(encoder.called_with, None);
    assert_eq!(sink.sent, Vec::new());
}

#[test]
fn queues_remaining_startup_frame_when_credits_exhaust_and_delivers_before_main_frames()
-> Result<(), TimelineExhausted> {
    let ts = Duration::from_millis(16);
    let packets = startup_packets(ts);
    let mut encoder = StubEncoder::producing(packets.clone());
    let mut sink = StubSink::replying(&[Sent::Writability(Writability::CreditExhausted)]);

    let Ok(StartupFrameOutcome::Emitted {
        sent_packets,
        writability,
        pending,
    }) = emit_startup_frame(Writability::Writable, ts, &mut encoder, &mut sink)
    else {
        panic!("expected startup frame to be emitted with pending frame");
    };

    assert_eq!(sent_packets, 1);
    assert_eq!(writability, Writability::CreditExhausted);
    assert_eq!(sink.sent, [packets[0].command.clone()]);
    assert_eq!(pending, [packets[1].clone()]);

    let mut rules = RunLoop::new(
        FrameSchedule::new(SIXTY, Duration::ZERO)?,
        writability,
        KEY_FRAME_INTERVAL,
    );
    rules.seed_startup_output(pending);
    let mut port = StubRunPort::default();

    let main_frame = EncodedOutput {
        command: VideoCommand::Frame {
            timestamp: Duration::from_millis(33),
            bytes: vec![0, 0, 0, 1, 0x65, 0x99],
        },
        key_frame: true,
    };
    assert_eq!(rules.encoded(main_frame.clone(), &mut port), Ok(()));

    assert_eq!(rules.deliver(&mut port), Ok(Flow::Continue));
    assert_eq!(port.sent, Vec::new());

    rules.set_writability(Writability::Writable);
    assert_eq!(rules.deliver(&mut port), Ok(Flow::Continue));
    assert_eq!(port.sent, [packets[1].command.clone(), main_frame.command]);
    Ok(())
}

#[test]
fn stops_immediately_when_session_ends_while_sending_startup_frame() {
    let ts = Duration::from_millis(16);
    let mut encoder = StubEncoder::producing(startup_packets(ts));
    let mut sink = StubSink::replying(&[Sent::SessionEnded]);

    let outcome = emit_startup_frame(Writability::Writable, ts, &mut encoder, &mut sink);

    assert_eq!(outcome, Ok(StartupFrameOutcome::SessionEnded));
    assert_eq!(sink.sent.len(), 1);
}

#[test]
fn focus_loss_mid_emission_drops_frame_and_does_not_reemit_startup_codec_configuration_on_resume()
-> Result<(), TimelineExhausted> {
    let ts = Duration::from_millis(16);
    let packets = startup_packets(ts);
    let mut encoder = StubEncoder::producing(packets.clone());
    let mut sink = StubSink::replying(&[Sent::Writability(Writability::Stopped)]);

    let Ok(StartupFrameOutcome::Emitted {
        sent_packets,
        writability,
        pending,
    }) = emit_startup_frame(Writability::Writable, ts, &mut encoder, &mut sink)
    else {
        panic!("expected startup emission to stop after focus loss");
    };

    assert_eq!(sent_packets, 1);
    assert_eq!(writability, Writability::Stopped);
    assert_eq!(pending, Vec::new());
    assert_eq!(sink.sent, [packets[0].command.clone()]);

    let mut rules = RunLoop::new(
        FrameSchedule::new(SIXTY, Duration::ZERO)?,
        writability,
        KEY_FRAME_INTERVAL,
    );
    rules.seed_startup_output(pending);
    let mut port = StubRunPort::default();

    rules.set_writability(Writability::Writable);
    assert_eq!(rules.deliver(&mut port), Ok(Flow::Continue));
    assert_eq!(port.sent, Vec::new());
    assert_eq!(port.key_frame_requests, [KeyFrameReason::Resume]);
    assert_eq!(port.redraw_requests, 1);

    let [live_config, live_frame] = live_encoder_packets(Duration::from_millis(33));
    assert_eq!(rules.encoded(live_config.clone(), &mut port), Ok(()));
    assert_eq!(rules.encoded(live_frame.clone(), &mut port), Ok(()));
    assert_eq!(rules.deliver(&mut port), Ok(Flow::Continue));
    assert_eq!(port.sent, [live_config.command, live_frame.command]);
    Ok(())
}

#[test]
fn startup_while_stopped_followed_by_resume_waits_for_live_encoder_codec_configuration()
-> Result<(), TimelineExhausted> {
    let ts = Duration::from_millis(16);
    let packets = startup_packets(ts);
    let mut encoder = StubEncoder::producing(packets.clone());
    let mut sink = StubSink::replying(&[]);

    assert_eq!(
        emit_startup_frame(Writability::Stopped, ts, &mut encoder, &mut sink),
        Ok(StartupFrameOutcome::Skipped)
    );
    assert_eq!(sink.sent, Vec::new());

    let mut rules = RunLoop::new(
        FrameSchedule::new(SIXTY, Duration::ZERO)?,
        Writability::Stopped,
        KEY_FRAME_INTERVAL,
    );
    rules.seed_startup_output(packets);
    let mut port = StubRunPort::default();

    rules.set_writability(Writability::Writable);
    assert_eq!(rules.deliver(&mut port), Ok(Flow::Continue));
    assert_eq!(port.sent, Vec::new());
    assert_eq!(port.key_frame_requests, [KeyFrameReason::Resume]);
    assert_eq!(port.redraw_requests, 1);

    let [live_config, live_frame] = live_encoder_packets(Duration::from_millis(33));
    assert_eq!(rules.encoded(live_config.clone(), &mut port), Ok(()));
    assert_eq!(rules.encoded(live_frame.clone(), &mut port), Ok(()));
    assert_eq!(rules.deliver(&mut port), Ok(Flow::Continue));
    assert_eq!(port.sent, [live_config.command, live_frame.command]);
    Ok(())
}

#[test]
fn focus_flap_after_writable_startup_only_reemits_live_encoder_codec_configuration()
-> Result<(), TimelineExhausted> {
    let ts = Duration::from_millis(16);
    let packets = startup_packets(ts);
    let mut encoder = StubEncoder::producing(packets.clone());
    let mut sink = StubSink::replying(&[]);

    let Ok(StartupFrameOutcome::Emitted {
        sent_packets,
        writability,
        pending,
    }) = emit_startup_frame(Writability::Writable, ts, &mut encoder, &mut sink)
    else {
        panic!("expected startup frame to be emitted");
    };
    assert_eq!(sent_packets, 2);
    assert_eq!(writability, Writability::Writable);
    assert_eq!(pending, Vec::new());
    assert_eq!(
        sink.sent,
        [packets[0].command.clone(), packets[1].command.clone()]
    );

    let mut rules = RunLoop::new(
        FrameSchedule::new(SIXTY, Duration::ZERO)?,
        writability,
        KEY_FRAME_INTERVAL,
    );
    rules.seed_startup_output(pending);
    let mut port = StubRunPort::default();

    rules.set_writability(Writability::Stopped);
    rules.set_writability(Writability::Writable);
    assert_eq!(rules.deliver(&mut port), Ok(Flow::Continue));
    assert_eq!(port.sent, Vec::new());
    assert_eq!(port.key_frame_requests, [KeyFrameReason::Resume]);
    assert_eq!(port.redraw_requests, 1);

    let [live_config, live_frame] = live_encoder_packets(Duration::from_millis(33));
    assert_eq!(rules.encoded(live_config.clone(), &mut port), Ok(()));
    assert_eq!(rules.encoded(live_frame.clone(), &mut port), Ok(()));
    assert_eq!(rules.deliver(&mut port), Ok(Flow::Continue));
    assert_eq!(port.sent, [live_config.command.clone(), live_frame.command]);
    port.sent.clear();
    port.key_frame_requests.clear();
    port.redraw_requests = 0;

    rules.set_writability(Writability::Stopped);
    rules.set_writability(Writability::Writable);
    assert_eq!(rules.deliver(&mut port), Ok(Flow::Continue));
    assert_eq!(port.sent, [live_config.command]);
    assert_eq!(port.key_frame_requests, [KeyFrameReason::Resume]);
    assert_eq!(port.redraw_requests, 1);
    Ok(())
}

#[test]
fn propagates_sink_send_failure_without_hiding_it() {
    struct FailingSink;

    impl StartupFrameSink for FailingSink {
        type Error = &'static str;

        fn send(&mut self, _command: VideoCommand) -> Result<Sent, Self::Error> {
            Err("transport busy")
        }
    }

    let ts = Duration::from_millis(16);
    let mut encoder = StubEncoder::producing(startup_packets(ts));
    let mut sink = FailingSink;

    let outcome = emit_startup_frame(Writability::Writable, ts, &mut encoder, &mut sink);

    assert_eq!(outcome, Err("transport busy"));
}
