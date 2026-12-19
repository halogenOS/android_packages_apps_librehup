// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use librehup_aap_media::{
    AudioCommand, AudioDisableReason, AudioEvent, AudioFocus, AudioFormat, AudioSink, MediaError,
    Writability,
};
use librehup_aap_protocol::{Message, Outbox, Service};

use super::support::{OutputOffer, ack, audio, config, incoming, offer, output};

fn selected() -> AudioSink {
    let bytes = output(&OutputOffer::audio(vec![
        audio(16_000, 16, 1),
        audio(48_000, 16, 2),
    ]));
    let offers = [offer(7, &bytes)];
    match AudioSink::select_media(&offers) {
        Some((_, sink)) => sink,
        None => panic!("test offer must select audio"),
    }
}

const fn stereo_48() -> AudioFormat {
    AudioFormat {
        sample_rate: 48_000,
        bit_depth: 16,
        channels: 2,
    }
}

fn opened() -> AudioSink {
    let mut sink = selected();
    let mut out = Outbox::new(sink.channel());
    assert!(sink.opened(Duration::ZERO, &mut out).is_ok());
    let (messages, events) = out.into_parts();
    assert_eq!(messages, [Message::new(7, 0x8000, false, true, vec![8, 1])]);
    assert!(matches!(events.as_slice(), [AudioEvent::Opened]));
    sink
}

fn command(sink: &mut AudioSink, command: AudioCommand) -> (Vec<Message>, Vec<AudioEvent>) {
    let mut out = Outbox::new(sink.channel());
    assert!(sink.command(command, Duration::ZERO, &mut out).is_ok());
    out.into_parts()
}

fn receive(sink: &mut AudioSink, id: u16, body: Vec<u8>) -> (Vec<Message>, Vec<AudioEvent>) {
    let mut out = Outbox::new(sink.channel());
    assert!(
        sink.receive(
            &incoming(sink.channel(), id, body),
            Duration::ZERO,
            &mut out
        )
        .is_ok()
    );
    out.into_parts()
}

fn started() -> AudioSink {
    let mut sink = opened();
    let _configured = receive(&mut sink, 0x8003, config(2, Some(1), &[0, 1]));
    let _started = command(&mut sink, AudioCommand::Start(stereo_48()));
    let _focused = command(&mut sink, AudioCommand::Focus(AudioFocus::Held));
    sink
}

#[test]
fn audio_lists_the_accepted_formats_and_starts_in_the_started_format_only_after_focus() {
    let mut sink = opened();
    let (messages, events) = receive(&mut sink, 0x8003, config(2, Some(1), &[0, 1]));
    assert_eq!(messages, []);
    let mono_16 = AudioFormat {
        sample_rate: 16_000,
        bit_depth: 16,
        channels: 1,
    };
    assert!(matches!(
        events.as_slice(),
        [AudioEvent::FormatsAccepted { formats, credit }]
            if *formats == [mono_16, stereo_48()] && credit.get() == 1
    ));
    assert_eq!(sink.writability(), Writability::Stopped);

    let (messages, _) = command(&mut sink, AudioCommand::Start(stereo_48()));
    assert_eq!(messages, []);
    let (messages, events) = command(&mut sink, AudioCommand::Focus(AudioFocus::Held));
    assert_eq!(
        messages,
        [Message::new(7, 0x8001, false, true, vec![8, 1, 16, 1])]
    );
    assert!(matches!(
        events.as_slice(),
        [AudioEvent::WritabilityChanged(Writability::Writable)]
    ));
}

#[test]
fn audio_packets_use_big_endian_microseconds_and_focus_loss_pauses() {
    let mut sink = started();
    let (messages, _) = command(
        &mut sink,
        AudioCommand::Frame {
            timestamp: Duration::from_micros(0x0102),
            bytes: vec![9, 8],
        },
    );
    assert_eq!(
        messages,
        [Message::new(
            7,
            0,
            false,
            true,
            vec![0, 0, 0, 0, 0, 0, 1, 2, 9, 8],
        )]
    );

    let _lost = command(&mut sink, AudioCommand::Focus(AudioFocus::Lost));
    let (messages, events) = command(
        &mut sink,
        AudioCommand::Frame {
            timestamp: Duration::ZERO,
            bytes: vec![1],
        },
    );
    assert_eq!(messages, []);
    assert!(matches!(
        events.as_slice(),
        [
            AudioEvent::PacketNotSent(Writability::Stopped),
            AudioEvent::CreditReturned(1)
        ]
    ));
    let _acknowledged = receive(&mut sink, 0x8004, ack(1, Some(1)));
    let (messages, _) = command(&mut sink, AudioCommand::Focus(AudioFocus::Held));
    assert_eq!(messages, []);
    assert_eq!(sink.writability(), Writability::Writable);
}

#[test]
fn underflow_is_only_reported_and_does_not_release_credit() {
    let mut sink = started();
    let _packet = command(
        &mut sink,
        AudioCommand::CodecConfiguration { bytes: vec![1] },
    );
    let (messages, events) = receive(&mut sink, 0x800b, Vec::new());
    assert_eq!(messages, []);
    assert!(matches!(events.as_slice(), [AudioEvent::Underflow]));
    assert_eq!(sink.writability(), Writability::CreditExhausted);
}

#[test]
fn a_bad_ack_stops_disables_and_closes_only_the_audio_sink() {
    let mut sink = started();
    let mut out = Outbox::new(sink.channel());
    let bad_ack = incoming(sink.channel(), 0x8004, ack(0, Some(0)));
    assert!(sink.receive(&bad_ack, Duration::ZERO, &mut out).is_ok());
    assert!(out.is_closed());
    let (messages, events) = out.into_parts();
    assert_eq!(messages, [Message::new(7, 0x8002, false, true, Vec::new())]);
    assert!(matches!(
        events.as_slice(),
        [
            AudioEvent::Disabled(AudioDisableReason::Stream(
                MediaError::AcknowledgementSession {
                    received: 0,
                    expected: 1
                }
            )),
            AudioEvent::WritabilityChanged(Writability::Stopped)
        ]
    ));
    assert_eq!(sink.writability(), Writability::Stopped);
}

#[test]
fn rejected_audio_configuration_disables_without_a_session_error() {
    let mut sink = opened();
    let (messages, events) = receive(&mut sink, 0x8003, config(0, Some(1), &[0]));
    assert_eq!(messages, []);
    assert!(matches!(
        events.as_slice(),
        [AudioEvent::Disabled(AudioDisableReason::Stream(
            MediaError::ConfigurationRejected { status: 0 }
        ))]
    ));
}

fn frame(sink: &mut AudioSink) -> (Vec<Message>, Vec<AudioEvent>) {
    command(
        sink,
        AudioCommand::Frame {
            timestamp: Duration::ZERO,
            bytes: vec![1],
        },
    )
}

#[test]
fn an_acknowledgement_returns_the_credit_of_its_packets() {
    let mut sink = started();
    let _sent = frame(&mut sink);
    let (_, events) = receive(&mut sink, 0x8004, ack(1, Some(1)));
    assert!(matches!(
        events.as_slice(),
        [
            AudioEvent::CreditReturned(1),
            AudioEvent::WritabilityChanged(Writability::Writable)
        ]
    ));
}

#[test]
fn a_stop_returns_the_unacknowledged_credit_and_holds_the_stream_through_focus() {
    let mut sink = started();
    let _sent = frame(&mut sink);
    let (messages, events) = command(&mut sink, AudioCommand::Stop);
    assert_eq!(messages, [Message::new(7, 0x8002, false, true, Vec::new())]);
    assert!(matches!(
        events.as_slice(),
        [
            AudioEvent::CreditReturned(1),
            AudioEvent::WritabilityChanged(Writability::Stopped)
        ]
    ));

    let _lost = command(&mut sink, AudioCommand::Focus(AudioFocus::Lost));
    let (messages, _) = command(&mut sink, AudioCommand::Focus(AudioFocus::Held));
    assert_eq!(messages, []);
    assert_eq!(sink.writability(), Writability::Stopped);
}

#[test]
fn a_start_after_a_stop_starts_a_new_session_and_ignores_the_acknowledgements_of_the_old_one() {
    let mut sink = started();
    let _sent = frame(&mut sink);
    let _stopped = command(&mut sink, AudioCommand::Stop);
    let (messages, events) = command(&mut sink, AudioCommand::Start(stereo_48()));
    assert_eq!(
        messages,
        [Message::new(7, 0x8001, false, true, vec![8, 2, 16, 1])]
    );
    assert!(matches!(
        events.as_slice(),
        [AudioEvent::WritabilityChanged(Writability::Writable)]
    ));

    let (messages, events) = receive(&mut sink, 0x8004, ack(1, Some(1)));
    assert_eq!(messages, []);
    assert!(matches!(events.as_slice(), [AudioEvent::CreditReturned(0)]));
    assert_eq!(sink.writability(), Writability::Writable);
}

#[test]
fn a_start_waits_for_the_focus() {
    let mut sink = started();
    let _stopped = command(&mut sink, AudioCommand::Stop);
    let _lost = command(&mut sink, AudioCommand::Focus(AudioFocus::Lost));
    let (messages, _) = command(&mut sink, AudioCommand::Start(stereo_48()));
    assert_eq!(messages, []);
    let (messages, _) = command(&mut sink, AudioCommand::Focus(AudioFocus::Held));
    assert_eq!(
        messages,
        [Message::new(7, 0x8001, false, true, vec![8, 2, 16, 1])]
    );
}

#[test]
fn a_stop_before_the_start_sends_nothing_and_keeps_the_stream_from_starting() {
    let mut sink = opened();
    let (messages, events) = command(&mut sink, AudioCommand::Stop);
    assert_eq!(messages, []);
    assert!(matches!(events.as_slice(), [AudioEvent::CreditReturned(0)]));
    let _configured = receive(&mut sink, 0x8003, config(2, Some(1), &[0, 1]));
    let (messages, _) = command(&mut sink, AudioCommand::Focus(AudioFocus::Held));
    assert_eq!(messages, []);
}

#[test]
fn focus_alone_does_not_start_the_stream() {
    let mut sink = opened();
    let _configured = receive(&mut sink, 0x8003, config(2, Some(1), &[0, 1]));
    let (messages, _) = command(&mut sink, AudioCommand::Focus(AudioFocus::Held));
    assert_eq!(messages, []);
    assert_eq!(sink.writability(), Writability::Stopped);
}

#[test]
fn a_start_in_a_format_that_the_receiver_did_not_accept_disables_the_stream() {
    let mut sink = opened();
    let _configured = receive(&mut sink, 0x8003, config(2, Some(1), &[1]));
    let mono_16 = AudioFormat {
        sample_rate: 16_000,
        bit_depth: 16,
        channels: 1,
    };
    let (messages, events) = command(&mut sink, AudioCommand::Start(mono_16));
    assert_eq!(messages, []);
    assert!(matches!(
        events.as_slice(),
        [AudioEvent::Disabled(AudioDisableReason::Stream(
            MediaError::StartOutsideAcceptedConfigurations
        ))]
    ));
}

#[test]
fn a_start_before_the_receiver_accepted_any_format_disables_the_stream() {
    let mut sink = opened();
    let (messages, events) = command(&mut sink, AudioCommand::Start(stereo_48()));
    assert_eq!(messages, []);
    assert!(matches!(
        events.as_slice(),
        [AudioEvent::Disabled(AudioDisableReason::Stream(
            MediaError::StartOutsideAcceptedConfigurations
        ))]
    ));
}

#[test]
fn a_restart_starts_the_new_session_in_the_newly_started_format() {
    let mut sink = started();
    let _stopped = command(&mut sink, AudioCommand::Stop);
    let mono_16 = AudioFormat {
        sample_rate: 16_000,
        bit_depth: 16,
        channels: 1,
    };
    let (messages, _) = command(&mut sink, AudioCommand::Start(mono_16));
    assert_eq!(
        messages,
        [Message::new(7, 0x8001, false, true, vec![8, 2, 16, 0])]
    );
}
