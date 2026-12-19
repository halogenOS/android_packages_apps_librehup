// SPDX-License-Identifier: GPL-3.0-only
use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::mem;
use std::num::{NonZeroU32, NonZeroU64};
use std::rc::Rc;
use std::time::Duration;

use librehup_aap_control::{AudioFocus, Command as ControlCommand};
use librehup_aap_media::{
    AudioCommand, AudioDisableReason, AudioEvent, AudioFormat, AudioSinkCommand, AudioSinkEvent,
    GuidanceAudio, MediaAudio, SystemAudio, Writability,
};
use librehup_aap_session::{Command, Event as SessionEvent};
use librehup_audio_convert::{ResamplerUnaddressable, VehicleFormatConverter};
use librehup_hosted_apps::BindingId;
use librehup_hosted_audio::test_support::{MemoryRing, Writer, byte_count, chunk, pattern, stereo};
use librehup_hosted_audio::{
    AudioCall, Capture, CaptureActivity, CapturedAudioDropped, ContractBreach, HostedAudio,
    MixLayer, PageSize, RingMemory, SampleEncoding, SentFormat, Source, StreamCall, StreamEnd,
    StreamFailure, StreamFault, StreamId, VehicleAudioChannel, VehicleAudioEvent, VehicleChannels,
    VehicleEncoding, VehicleFocus, VehicleFormat,
};
use librehup_projection_api::SessionId;

use super::{AudioPort, HostedAudioRelay, VehicleAudioUpdate, vehicle_audio_event, vehicle_focus};

const PAGE: PageSize = match NonZeroU64::new(4096) {
    Some(bytes) => PageSize::new(bytes),
    None => panic!(),
};
const MEMORY: RingMemory = RingMemory::new(PAGE, u64::MAX);
const CREDIT: NonZeroU32 = match NonZeroU32::new(4) {
    Some(credit) => credit,
    None => panic!(),
};
const SESSION: SessionId = SessionId::new(1);
const APP: BindingId = BindingId::new(1);
const NOW: Duration = Duration::ZERO;

#[derive(Debug, PartialEq)]
enum Sent {
    RequestFocus,
    ReleaseFocus,
    Start(AudioFormat),
    Stop,
    Frame(Vec<u8>),
    App(BindingId, AudioCall),
    Guidance(SinkSent),
    System(SinkSent),
}

#[derive(Debug, PartialEq)]
enum SinkSent {
    Start(AudioFormat),
    Stop,
    Frame(Vec<u8>),
}

fn sink_sent(command: &AudioCommand) -> SinkSent {
    match command {
        AudioCommand::Start(format) => SinkSent::Start(*format),
        AudioCommand::Stop => SinkSent::Stop,
        AudioCommand::Frame { bytes, .. } => SinkSent::Frame(bytes.clone()),
        command => panic!("unexpected {command:?} for an audio sink"),
    }
}

#[derive(Clone, Default)]
struct Recorder {
    sent: Rc<RefCell<Vec<Sent>>>,
    failures: Rc<RefCell<Vec<StreamFailure<ResamplerUnaddressable>>>>,
    dropped: Rc<RefCell<Vec<CapturedAudioDropped>>>,
    refusing: Rc<Cell<bool>>,
}

impl Recorder {
    fn take(&self) -> Vec<Sent> {
        mem::take(&mut self.sent.borrow_mut())
    }
}

impl AudioPort<ResamplerUnaddressable> for Recorder {
    fn command(&mut self, command: Command) -> bool {
        if let Some(guidance) = command.get::<AudioSinkCommand<GuidanceAudio>>() {
            self.sent
                .borrow_mut()
                .push(Sent::Guidance(sink_sent(&guidance.command)));
            return true;
        }
        if let Some(system) = command.get::<AudioSinkCommand<SystemAudio>>() {
            self.sent
                .borrow_mut()
                .push(Sent::System(sink_sent(&system.command)));
            return true;
        }
        let sent = match (
            command.get::<ControlCommand>(),
            command.get::<AudioSinkCommand<MediaAudio>>(),
        ) {
            (Some(ControlCommand::RequestAudioFocus), _) => Sent::RequestFocus,
            (Some(ControlCommand::ReleaseAudioFocus), _) => Sent::ReleaseFocus,
            (_, Some(AudioSinkCommand { command, .. })) => match command {
                AudioCommand::Start(format) => Sent::Start(*format),
                AudioCommand::Stop => Sent::Stop,
                AudioCommand::Frame { bytes, .. } => {
                    if self.refusing.get() {
                        return false;
                    }
                    Sent::Frame(bytes.clone())
                }
                command => panic!("unexpected {command:?} for the media audio"),
            },
            _ => panic!("unexpected {command:?} for the media audio"),
        };
        self.sent.borrow_mut().push(sent);
        true
    }

    fn tell(&mut self, binding: BindingId, call: AudioCall) {
        self.sent.borrow_mut().push(Sent::App(binding, call));
    }

    fn report(&mut self, failure: StreamFailure<ResamplerUnaddressable>) {
        self.failures.borrow_mut().push(failure);
    }

    fn report_dropped(&mut self, dropped: CapturedAudioDropped) {
        self.dropped.borrow_mut().push(dropped);
    }
}

type Relay = HostedAudioRelay<MemoryRing, VehicleFormatConverter, Recorder>;

fn vehicle_format() -> VehicleFormat {
    VehicleFormat::new(48_000, VehicleEncoding::Pcm16, VehicleChannels::Stereo)
        .unwrap_or_else(|_| panic!())
}

fn packet() -> u64 {
    let format = vehicle_format().pcm();
    format.packet_frames() * format.frame_bytes()
}

fn media(event: AudioEvent) -> SessionEvent {
    SessionEvent::new(AudioSinkEvent::<MediaAudio>::new(event))
}

const STEREO_48_16: AudioFormat = AudioFormat {
    sample_rate: 48_000,
    bit_depth: 16,
    channels: 2,
};

const STEREO_48_24: AudioFormat = AudioFormat {
    sample_rate: 48_000,
    bit_depth: 24,
    channels: 2,
};

fn formats_accepted() -> SessionEvent {
    media(AudioEvent::FormatsAccepted {
        formats: vec![STEREO_48_16],
        credit: CREDIT,
    })
}

fn follow(relay: &mut Relay, session: SessionId, event: &SessionEvent, now: Duration) {
    let Ok(Some(update)) = vehicle_audio_event(event) else {
        panic!("the session event tells about the audio of the vehicle");
    };
    relay.vehicle(session, update, now);
    relay.run(now);
}

fn guidance(event: AudioEvent) -> SessionEvent {
    SessionEvent::new(AudioSinkEvent::<GuidanceAudio>::new(event))
}

fn media_audio(relay: &mut Relay) -> &mut HostedAudio<MemoryRing, VehicleFormatConverter> {
    relay.audio(VehicleAudioChannel::Media)
}

fn connected() -> (Relay, Recorder) {
    let port = Recorder::default();
    let mut relay = Relay::new(MEMORY);
    relay.connect(SESSION, port.clone(), NOW);
    follow(&mut relay, SESSION, &formats_accepted(), NOW);
    media_audio(&mut relay).follow(&BTreeSet::from([APP]), NOW);
    relay.run(NOW);
    assert_eq!(
        port.take(),
        [Sent::App(APP, AudioCall::Offer(vehicle_format()))]
    );
    (relay, port)
}

fn play(relay: &mut Relay, packets: u64) -> (StreamId, Writer) {
    let format = SentFormat {
        sample_rate: Ok(48_000),
        encoding: Some(SampleEncoding::Pcm16),
        channels: Some(stereo()),
    };
    let Ok(opened) = media_audio(relay).open(APP, format, MixLayer::Foreground, NOW) else {
        panic!("the stream opens");
    };
    let ring = MemoryRing::new(opened.size);
    let mut writer = Writer::new(ring.clone());
    writer.write_pattern(packets * packet());
    media_audio(relay).ring(opened.stream, ring, NOW);
    media_audio(relay).call(opened.stream, StreamCall::Play, NOW);
    relay.run(NOW);
    (opened.stream, writer)
}

fn run_slots(relay: &mut Relay, port: &Recorder) -> Vec<Sent> {
    let mut sent = port.take();
    while let Some(at) = relay.deadline() {
        relay.run(at);
        let slot = port.take();
        if slot.is_empty() {
            break;
        }
        sent.extend(slot);
    }
    sent
}

fn frames(sent: &[Sent]) -> Vec<u8> {
    sent.iter()
        .filter_map(|sent| match sent {
            Sent::Frame(bytes) => Some(bytes.as_slice()),
            _ => None,
        })
        .flatten()
        .copied()
        .collect()
}

#[test]
fn the_song_of_an_app_reaches_the_vehicle_unchanged_while_the_vehicle_grants_the_focus() {
    let (mut relay, port) = connected();
    let (stream, writer) = play(&mut relay, 2);
    assert_eq!(port.take(), [Sent::RequestFocus]);

    follow(
        &mut relay,
        SESSION,
        &SessionEvent::new(AudioFocus::Gain),
        NOW,
    );
    let mut started = port.take();
    while let Some(at) = relay
        .deadline()
        .filter(|_| byte_count(&frames(&started)) < writer.position())
    {
        relay.run(at);
        started.extend(port.take());
    }
    assert_eq!(started.first(), Some(&Sent::Start(STEREO_48_16)));
    assert_eq!(frames(&started), pattern(0, writer.position()));

    media_audio(&mut relay).call(stream, StreamCall::Pause, NOW);
    relay.run(NOW);
    assert_eq!(port.take(), []);
    let mut stopped = Vec::new();
    for _ in 0..=CREDIT.get() {
        let Some(at) = relay.deadline() else {
            break;
        };
        relay.run(at);
        stopped.extend(port.take());
    }
    assert_eq!(
        relay.deadline(),
        None,
        "the vehicle plays out the packets it holds and stops"
    );
    assert_eq!(stopped, [Sent::Stop]);
}

#[test]
fn captured_audio_plays_on_widened_once_the_vehicle_selects_24_bits() {
    let port = Recorder::default();
    let mut relay = Relay::new(MEMORY);
    relay.connect(SESSION, port.clone(), NOW);
    follow(&mut relay, SESSION, &formats_accepted(), NOW);
    let captured = vehicle_format().pcm();
    let Ok(mut capture) = media_audio(&mut relay).capture(
        captured,
        chunk(2 * packet()),
        CaptureActivity::Continuous,
        NOW,
    ) else {
        panic!("the capture opens");
    };
    relay.run(NOW);
    assert_eq!(port.take(), [Sent::RequestFocus]);

    let wide = media(AudioEvent::FormatsAccepted {
        formats: vec![STEREO_48_24],
        credit: CREDIT,
    });
    follow(&mut relay, SESSION, &wide, NOW);
    assert_eq!(port.take(), []);
    follow(
        &mut relay,
        SESSION,
        &SessionEvent::new(AudioFocus::Gain),
        NOW,
    );
    let sent = pattern(0, 2 * packet());
    assert_eq!(capture.writer.write(sent.clone()), Ok(()));
    let widened: Vec<u8> = sent
        .as_chunks::<2>()
        .0
        .iter()
        .flat_map(|sample| [0, sample[0], sample[1]])
        .collect();
    let played = run_slots(&mut relay, &port);
    assert_eq!(played.first(), Some(&Sent::Start(STEREO_48_24)));
    assert_eq!(frames(&played), widened);
    assert_eq!(port.dropped.borrow()[..], []);
}

#[test]
fn the_death_of_the_app_stops_the_vehicle_and_returns_the_focus() {
    let (mut relay, port) = connected();
    let (_, writer) = play(&mut relay, 2);
    follow(
        &mut relay,
        SESSION,
        &SessionEvent::new(AudioFocus::Gain),
        NOW,
    );
    drop(port.take());

    media_audio(&mut relay).follow(&BTreeSet::new(), NOW);
    relay.run(NOW);
    assert_eq!(port.take(), [Sent::Stop, Sent::ReleaseFocus]);
    assert_eq!(writer.ring().ended(), Some(StreamEnd::Gone));
}

#[test]
fn a_disconnected_vehicle_withdraws_the_audio_channel_and_hears_nothing_after() {
    let (mut relay, port) = connected();
    let (stream, writer) = play(&mut relay, 2);
    drop(port.take());

    relay.disconnect(SESSION, NOW);
    assert_eq!(
        port.take(),
        [Sent::App(APP, AudioCall::Withdraw), Sent::ReleaseFocus]
    );
    assert_eq!(writer.ring().ended(), Some(StreamEnd::Gone));

    media_audio(&mut relay).call(stream, StreamCall::Play, NOW);
    media_audio(&mut relay).follow(&BTreeSet::new(), NOW);
    relay.run(NOW);
    assert_eq!(port.take(), []);
}

#[test]
fn the_end_of_another_session_leaves_the_connected_vehicle() {
    let (mut relay, port) = connected();
    relay.disconnect(SessionId::new(2), NOW);
    assert_eq!(port.take(), []);
    media_audio(&mut relay).follow(&BTreeSet::from([APP, BindingId::new(2)]), NOW);
    relay.run(NOW);
    assert_eq!(
        port.take(),
        [Sent::App(
            BindingId::new(2),
            AudioCall::Offer(vehicle_format())
        )]
    );
}

#[test]
fn the_vehicle_of_another_session_changes_nothing() {
    let (mut relay, port) = connected();
    let (_, writer) = play(&mut relay, 2);
    drop(port.take());
    follow(
        &mut relay,
        SessionId::new(2),
        &SessionEvent::new(AudioFocus::Gain),
        NOW,
    );
    assert_eq!(run_slots(&mut relay, &port), []);
    assert_eq!(writer.ring().ended(), None);
}

#[test]
fn a_frame_that_does_not_reach_the_session_ends_the_audio_of_the_vehicle() {
    let (mut relay, port) = connected();
    let (_, writer) = play(&mut relay, 2);
    drop(port.take());
    port.refusing.set(true);
    follow(
        &mut relay,
        SESSION,
        &SessionEvent::new(AudioFocus::Gain),
        NOW,
    );
    assert_eq!(
        run_slots(&mut relay, &port),
        [
            Sent::Start(STEREO_48_16),
            Sent::ReleaseFocus,
            Sent::App(APP, AudioCall::Withdraw)
        ]
    );
    assert_eq!(writer.ring().ended(), Some(StreamEnd::Gone));
}

#[test]
fn a_broken_contract_goes_to_the_port_and_ends_the_stream() {
    let (mut relay, port) = connected();
    let (_, writer) = play(&mut relay, 2);
    writer.ring().store_write_position(-1);
    follow(
        &mut relay,
        SESSION,
        &SessionEvent::new(AudioFocus::Gain),
        NOW,
    );
    drop(run_slots(&mut relay, &port));
    assert!(matches!(
        port.failures.borrow().as_slice(),
        [StreamFailure {
            source: Source::App(APP),
            fault: StreamFault::Breach(ContractBreach::Malformed(_)),
        }]
    ));
    assert_eq!(writer.ring().ended(), Some(StreamEnd::Invalid));
}

#[test]
fn the_media_channel_returns_credit_only_through_the_credit_it_reports() {
    assert!(matches!(
        vehicle_audio_event(&media(AudioEvent::CreditReturned(3))),
        Ok(Some(VehicleAudioUpdate::Channel {
            channel: VehicleAudioChannel::Media,
            event: VehicleAudioEvent::CreditReturned(3)
        }))
    ));
    assert!(matches!(
        vehicle_audio_event(&media(AudioEvent::PacketNotSent(Writability::Stopped))),
        Ok(None)
    ));
}

#[test]
fn a_disabled_media_channel_ends_the_audio_of_the_vehicle() {
    let event = media(AudioEvent::Disabled(AudioDisableReason::OpenRefused));
    assert!(matches!(
        vehicle_audio_event(&event),
        Ok(Some(VehicleAudioUpdate::Channel {
            channel: VehicleAudioChannel::Media,
            event: VehicleAudioEvent::Ended
        }))
    ));
}

#[test]
fn the_vehicle_focus_maps_to_how_each_channel_plays() {
    use VehicleAudioChannel::{Guidance, Media, System};
    for (focus, media, guidance, system) in [
        (
            AudioFocus::Gain,
            VehicleFocus::Gain,
            VehicleFocus::Gain,
            VehicleFocus::Gain,
        ),
        (
            AudioFocus::GainTransient,
            VehicleFocus::Gain,
            VehicleFocus::Gain,
            VehicleFocus::Gain,
        ),
        (
            AudioFocus::GainMediaOnly,
            VehicleFocus::Gain,
            VehicleFocus::Transient,
            VehicleFocus::Transient,
        ),
        (
            AudioFocus::LossTransientCanDuck,
            VehicleFocus::Duck,
            VehicleFocus::Duck,
            VehicleFocus::Duck,
        ),
        (
            AudioFocus::LossTransient,
            VehicleFocus::Transient,
            VehicleFocus::Transient,
            VehicleFocus::Transient,
        ),
        (
            AudioFocus::GainTransientGuidanceOnly,
            VehicleFocus::Transient,
            VehicleFocus::Gain,
            VehicleFocus::Transient,
        ),
        (
            AudioFocus::Loss,
            VehicleFocus::Lost,
            VehicleFocus::Lost,
            VehicleFocus::Lost,
        ),
    ] {
        assert_eq!(
            [Media, Guidance, System].map(|channel| vehicle_focus(focus, channel)),
            [media, guidance, system],
            "{focus:?}"
        );
    }
    assert!(matches!(
        vehicle_audio_event(&SessionEvent::new(AudioFocus::Gain)),
        Ok(Some(VehicleAudioUpdate::Focus(AudioFocus::Gain)))
    ));
}

#[test]
fn the_guidance_and_system_sinks_tell_about_their_own_channels() {
    let credit = || AudioEvent::CreditReturned(1);
    for (event, sink) in [
        (guidance(credit()), VehicleAudioChannel::Guidance),
        (
            SessionEvent::new(AudioSinkEvent::<SystemAudio>::new(credit())),
            VehicleAudioChannel::System,
        ),
    ] {
        assert!(matches!(
            vehicle_audio_event(&event),
            Ok(Some(VehicleAudioUpdate::Channel {
                channel,
                event: VehicleAudioEvent::CreditReturned(1)
            })) if channel == sink
        ));
    }
}

fn guidance_channel(relay: &mut Relay, port: &Recorder) -> Capture {
    let accepted = guidance(AudioEvent::FormatsAccepted {
        formats: vec![STEREO_48_16],
        credit: CREDIT,
    });
    follow(relay, SESSION, &accepted, NOW);
    let Ok(capture) = relay.audio(VehicleAudioChannel::Guidance).capture(
        vehicle_format().pcm(),
        chunk(packet()),
        CaptureActivity::Reported {
            tail: Duration::ZERO,
        },
        NOW,
    ) else {
        panic!("the guidance capture opens");
    };
    relay.run(NOW);
    assert_eq!(port.take(), []);
    capture
}

fn report(relay: &mut Relay, channel: VehicleAudioChannel, capture: &Capture, active: bool) {
    relay
        .audio(channel)
        .capture_active(capture.stream, active, NOW);
    relay.run(NOW);
}

#[test]
fn rerouted_guidance_plays_on_the_guidance_channel_of_the_vehicle() {
    let (mut relay, port) = connected();
    let mut capture = guidance_channel(&mut relay, &port);
    report(&mut relay, VehicleAudioChannel::Guidance, &capture, true);
    assert_eq!(port.take(), [Sent::RequestFocus]);
    follow(
        &mut relay,
        SESSION,
        &SessionEvent::new(AudioFocus::GainTransientGuidanceOnly),
        NOW,
    );
    assert_eq!(port.take(), [Sent::Guidance(SinkSent::Start(STEREO_48_16))]);
    assert_eq!(capture.writer.write(pattern(0, packet())), Ok(()));
    assert_eq!(
        run_slots(&mut relay, &port),
        [Sent::Guidance(SinkSent::Frame(pattern(0, packet())))]
    );
}

#[test]
fn a_channel_that_wants_the_focus_while_another_holds_it_plays_at_once() {
    let (mut relay, port) = connected();
    let (stream, _writer) = play(&mut relay, 2);
    follow(
        &mut relay,
        SESSION,
        &SessionEvent::new(AudioFocus::Gain),
        NOW,
    );
    drop(run_slots(&mut relay, &port));
    let capture = guidance_channel(&mut relay, &port);
    report(&mut relay, VehicleAudioChannel::Guidance, &capture, true);
    assert_eq!(port.take(), [Sent::Guidance(SinkSent::Start(STEREO_48_16))]);

    media_audio(&mut relay).call(stream, StreamCall::Close, NOW);
    relay.run(NOW);
    assert_eq!(port.take(), [Sent::Stop]);

    report(&mut relay, VehicleAudioChannel::Guidance, &capture, false);
    assert_eq!(
        run_slots(&mut relay, &port),
        [Sent::Guidance(SinkSent::Stop), Sent::ReleaseFocus]
    );
}

#[test]
fn a_disconnect_ends_every_channel_of_the_vehicle() {
    let (mut relay, port) = connected();
    let mut capture = guidance_channel(&mut relay, &port);
    relay.disconnect(SESSION, NOW);
    assert_eq!(port.take(), [Sent::App(APP, AudioCall::Withdraw)]);
    assert_eq!(
        capture.writer.write(pattern(0, packet())),
        Err(librehup_hosted_audio::CaptureEnded)
    );
}

#[test]
fn a_media_format_outside_what_librehup_plays_is_an_error() {
    for format in [
        AudioFormat {
            sample_rate: 48_000,
            bit_depth: 32,
            channels: 2,
        },
        AudioFormat {
            sample_rate: 48_000,
            bit_depth: 16,
            channels: 6,
        },
        AudioFormat {
            sample_rate: 4_000,
            bit_depth: 16,
            channels: 2,
        },
    ] {
        let event = media(AudioEvent::FormatsAccepted {
            formats: vec![format],
            credit: CREDIT,
        });
        assert!(vehicle_audio_event(&event).is_err());
    }
}

#[test]
fn the_vehicle_formats_are_the_accepted_formats_that_librehup_plays_in_the_order_of_the_vehicle() {
    let event = media(AudioEvent::FormatsAccepted {
        formats: vec![
            STEREO_48_24,
            AudioFormat {
                sample_rate: 4_000,
                bit_depth: 16,
                channels: 2,
            },
            STEREO_48_16,
        ],
        credit: CREDIT,
    });
    let Ok(Some(VehicleAudioUpdate::Channel {
        channel: VehicleAudioChannel::Media,
        event: VehicleAudioEvent::FormatsAccepted { formats, credit },
    })) = vehicle_audio_event(&event)
    else {
        panic!("the vehicle accepts formats that librehup plays");
    };
    let wide = VehicleFormat::new(
        48_000,
        VehicleEncoding::Pcm24Packed,
        VehicleChannels::Stereo,
    )
    .unwrap_or_else(|_| panic!("librehup plays 48 kHz"));
    assert_eq!(formats.iter().collect::<Vec<_>>(), [wide, vehicle_format()]);
    assert_eq!(credit, CREDIT);
}
