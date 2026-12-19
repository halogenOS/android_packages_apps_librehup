// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use librehup_aap_media::{
    MediaError, VideoCommand, VideoError, VideoEvent, VideoSink, Writability,
};
use librehup_aap_protocol::{Message, Outbox, Service};

use super::support::{
    OutputOffer, VideoConfigurationOffer, ack, config, every_offer, focus, incoming, offer, output,
    video,
};

fn selected() -> VideoSink {
    let bytes = output(&OutputOffer::video(video(&VideoConfigurationOffer::new(1))));
    let offers = [offer(3, &bytes)];
    match VideoSink::select(&offers, &every_offer()) {
        Ok((_, sink)) => sink,
        Err(error) => panic!("test offer must select video: {error}"),
    }
}

fn opened() -> VideoSink {
    let mut sink = selected();
    let mut out = Outbox::new(sink.channel());
    assert!(sink.opened(Duration::ZERO, &mut out).is_ok());
    let (messages, events) = out.into_parts();
    assert_eq!(messages, [Message::new(3, 0x8000, false, true, vec![8, 3])]);
    assert_eq!(events, []);
    sink
}

fn receive(sink: &mut VideoSink, id: u16, body: Vec<u8>) -> (Vec<Message>, Vec<VideoEvent>) {
    let mut out = Outbox::new(sink.channel());
    let result = sink.receive(
        &incoming(sink.channel(), id, body),
        Duration::ZERO,
        &mut out,
    );
    assert!(result.is_ok());
    out.into_parts()
}

fn command(sink: &mut VideoSink, command: VideoCommand) -> (Vec<Message>, Vec<VideoEvent>) {
    let mut out = Outbox::new(sink.channel());
    assert!(sink.command(command, Duration::ZERO, &mut out).is_ok());
    out.into_parts()
}

fn configured() -> VideoSink {
    let mut sink = opened();
    let _wait = receive(&mut sink, 0x8003, config(1, None, &[]));
    let _accepted = receive(&mut sink, 0x8003, config(2, Some(1), &[0]));
    sink
}

fn started() -> VideoSink {
    let mut sink = configured();
    let (messages, _) = receive(&mut sink, 0x8008, focus(1));
    assert_eq!(
        messages,
        [Message::new(3, 0x8001, false, true, vec![8, 0, 16, 0])]
    );
    sink
}

#[test]
fn setup_waits_for_acceptance_and_start_serializes_required_zeroes() {
    let mut sink = opened();
    let (messages, events) = receive(&mut sink, 0x8003, config(1, None, &[]));
    assert_eq!(messages, []);
    assert_eq!(events, []);
    assert_eq!(sink.writability(), Writability::Stopped);

    let (messages, events) = receive(&mut sink, 0x8003, config(2, Some(1), &[0]));
    assert_eq!(messages, []);
    assert!(matches!(events.as_slice(), [VideoEvent::DisplayChanged(_)]));
    assert_eq!(sink.deadline(), Some(Duration::ZERO));

    let mut out = Outbox::new(sink.channel());
    assert!(sink.advance(Duration::ZERO, &mut out).is_ok());
    assert_eq!(sink.deadline(), Some(Duration::from_millis(1_000)));
    assert!(sink.advance(Duration::from_millis(999), &mut out).is_ok());
    assert!(sink.advance(Duration::from_millis(1_000), &mut out).is_ok());
    let (messages, _) = out.into_parts();
    assert_eq!(
        messages,
        [Message::new(3, 0x8007, false, true, vec![16, 1])]
    );

    let (messages, events) = receive(&mut sink, 0x8008, focus(1));
    assert_eq!(
        messages,
        [Message::new(3, 0x8001, false, true, vec![8, 0, 16, 0])]
    );
    assert!(events.contains(&VideoEvent::WritabilityChanged(Writability::Writable)));
}

#[test]
fn native_focus_before_the_initial_grant_requests_projection_immediately() {
    let mut sink = configured();
    let (messages, _) = receive(&mut sink, 0x8008, focus(2));
    assert_eq!(
        messages,
        [Message::new(3, 0x8007, false, true, vec![16, 1])]
    );
    assert_eq!(sink.deadline(), None);
}

#[test]
fn packets_require_focus_and_credit_and_are_never_queued() {
    let mut sink = started();
    let (messages, events) = command(
        &mut sink,
        VideoCommand::Frame {
            timestamp: Duration::from_micros(1),
            bytes: vec![0xaa, 0xbb],
        },
    );
    assert_eq!(
        messages,
        [Message::new(
            3,
            0,
            false,
            true,
            vec![0, 0, 0, 0, 0, 0, 0, 1, 0xaa, 0xbb],
        )]
    );
    assert_eq!(
        events,
        [VideoEvent::WritabilityChanged(Writability::CreditExhausted)]
    );

    let (messages, events) = command(
        &mut sink,
        VideoCommand::Frame {
            timestamp: Duration::from_micros(2),
            bytes: vec![0xcc],
        },
    );
    assert_eq!(messages, []);
    assert_eq!(
        events,
        [VideoEvent::PacketNotSent(Writability::CreditExhausted)]
    );

    let (messages, events) = receive(&mut sink, 0x8008, focus(2));
    assert_eq!(messages, []);
    assert_eq!(
        events[1],
        VideoEvent::WritabilityChanged(Writability::Stopped)
    );
    let (messages, events) = receive(&mut sink, 0x8004, ack(0, Some(1)));
    assert_eq!(messages, []);
    assert_eq!(events, [VideoEvent::FramesAcknowledged(1)]);
    assert_eq!(sink.writability(), Writability::Stopped);

    let (messages, _) = receive(&mut sink, 0x8008, focus(4));
    assert_eq!(messages, []);
    assert_eq!(sink.writability(), Writability::Writable);

    let (messages, _) = command(
        &mut sink,
        VideoCommand::Frame {
            timestamp: Duration::from_micros(3),
            bytes: vec![0xdd],
        },
    );
    assert_eq!(messages.len(), 1);
    let (_, resumed_ack_events) = receive(&mut sink, 0x8004, ack(0, Some(1)));
    assert_eq!(
        resumed_ack_events,
        [
            VideoEvent::FramesAcknowledged(1),
            VideoEvent::WritabilityChanged(Writability::Writable),
        ]
    );

    let (messages, _) = command(
        &mut sink,
        VideoCommand::Frame {
            timestamp: Duration::from_micros(4),
            bytes: vec![0xee],
        },
    );
    assert_eq!(messages.len(), 1);
    let (_, next_ack_events) = receive(&mut sink, 0x8004, ack(0, Some(1)));
    assert_eq!(
        next_ack_events,
        [
            VideoEvent::FramesAcknowledged(1),
            VideoEvent::WritabilityChanged(Writability::Writable),
        ]
    );
}

#[test]
fn codec_configuration_consumes_credit_without_a_timestamp() {
    let mut sink = started();
    let (messages, _) = command(
        &mut sink,
        VideoCommand::CodecConfiguration { bytes: vec![1, 2] },
    );
    assert_eq!(messages, [Message::new(3, 1, false, true, vec![1, 2])]);
}

#[test]
fn bad_video_acknowledgements_are_typed_fatal_errors() {
    let mut sink = started();
    let mut out = Outbox::new(sink.channel());
    let wrong = sink.receive(
        &incoming(sink.channel(), 0x8004, ack(1, Some(0))),
        Duration::ZERO,
        &mut out,
    );
    assert!(matches!(
        wrong,
        Err(VideoError::Stream(MediaError::AcknowledgementSession {
            received: 1,
            expected: 0
        }))
    ));

    let mut sink = started();
    let mut out = Outbox::new(sink.channel());
    let excess = sink.receive(
        &incoming(sink.channel(), 0x8004, ack(0, Some(1))),
        Duration::ZERO,
        &mut out,
    );
    assert!(matches!(
        excess,
        Err(VideoError::Stream(
            MediaError::AcknowledgementExceedsOutstanding {
                count: 1,
                outstanding: 0
            }
        ))
    ));
}

#[test]
fn rejected_or_unusable_video_configuration_is_fatal() {
    for body in [
        config(3, Some(1), &[0]),
        config(2, None, &[0]),
        config(2, Some(0), &[0]),
        config(2, Some(1), &[]),
        config(2, Some(1), &[8]),
    ] {
        let mut sink = opened();
        let mut out = Outbox::new(sink.channel());
        assert!(
            sink.receive(
                &incoming(sink.channel(), 0x8003, body),
                Duration::ZERO,
                &mut out,
            )
            .is_err()
        );
    }
}
