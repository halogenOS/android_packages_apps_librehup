// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeSet;
use std::f64::consts::FRAC_PI_2;
use std::num::{NonZeroU32, NonZeroU64};
use std::time::Duration;

use librehup_hosted_apps::BindingId;

use super::HostedAudio;
use crate::test_support::{Halving, MemoryRing, Writer, at, pattern, single_level, stereo};
use crate::{
    AudioCall, Converter, Effect, MixLayer, PageSize, Played, Position, Refusal, RingMemory,
    RingSize, SampleEncoding, SentFormat, StreamCall, StreamEnd, StreamId, VehicleAudioCommand,
    VehicleAudioEvent, VehicleChannels, VehicleEncoding, VehicleFocus, VehicleFormat,
    VehicleFormats,
};

const PAGE: PageSize = match NonZeroU64::new(4096) {
    Some(bytes) => PageSize::new(bytes),
    None => panic!(),
};
const MEMORY: RingMemory = RingMemory::new(PAGE, u64::MAX);
const CREDIT: NonZeroU32 = match NonZeroU32::new(4) {
    Some(credit) => credit,
    None => panic!(),
};
const APP: BindingId = BindingId::new(1);
const OTHER: BindingId = BindingId::new(2);
const NOTHING: [Effect; 0] = [];
const NO_RING: [RingSize; 0] = [];
const NO_FRAME: [Vec<u8>; 0] = [];
const FULL_LEVEL: i16 = 10_000;
const HOLD_FRAMES: usize = 240;

const ROUNDING: i32 = 2;

mod capture;
mod device_outputs;
mod fades;
mod mixing;
mod reported_capture;
mod sizing;
mod stream_calls;
mod vehicle_formats;

fn vehicle_format() -> VehicleFormat {
    VehicleFormat::new(48_000, VehicleEncoding::Pcm16, VehicleChannels::Stereo)
        .unwrap_or_else(|_| panic!())
}

fn vehicle_formats() -> VehicleFormats {
    VehicleFormats::new([vehicle_format()])
        .unwrap_or_else(|| panic!("the vehicle accepts its format"))
}

fn packet() -> u64 {
    vehicle_format().pcm().packet_bytes()
}

fn slot_length() -> Duration {
    Duration::from_secs(vehicle_format().pcm().packet_frames())
        / vehicle_format().pcm().sample_rate()
}

fn start_size() -> u64 {
    PAGE.start_size(CREDIT, vehicle_format().pcm()).bytes()
}

fn hires_packet() -> u64 {
    let Ok(hires) = crate::PcmFormat::try_from(hires()) else {
        panic!("librehup plays 96 kHz");
    };
    hires.packet_bytes()
}

fn format(sample_rate: u32, encoding: SampleEncoding) -> SentFormat {
    SentFormat {
        sample_rate: Ok(sample_rate),
        encoding: Some(encoding),
        channels: Some(stereo()),
    }
}

fn song() -> SentFormat {
    format(48_000, SampleEncoding::Pcm16)
}

fn hires() -> SentFormat {
    format(96_000, SampleEncoding::Pcm24Packed)
}

fn frames(effects: &[Effect]) -> Vec<Vec<u8>> {
    effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::Vehicle(VehicleAudioCommand::Frame { bytes, .. }) => Some(bytes.clone()),
            _ => None,
        })
        .collect()
}

fn last_level(effects: &[Effect]) -> i16 {
    let sent = frames(effects).concat();
    let Some(last) = sent.as_chunks::<2>().0.last() else {
        panic!("the vehicle got a frame");
    };
    i16::from_le_bytes(*last)
}

fn lowered_under_a_foreground_at_full_level(sum: i16) -> bool {
    FULL_LEVEL < sum && sum < FULL_LEVEL + FULL_LEVEL / 4
}

fn level(effects: &[Effect]) -> i16 {
    single_level(&frames(effects).concat())
}

fn dithered_around(effects: &[Effect], level: i16) -> bool {
    let sent = frames(effects).concat();
    !sent.is_empty()
        && (sent.as_chunks::<2>().0.iter())
            .all(|sample| i16::from_le_bytes(*sample).abs_diff(level) <= 1)
}

fn rising(level: i16, frame: usize, of: usize) -> f64 {
    let share = f64::from(u32::try_from(frame.min(of)).unwrap_or(u32::MAX))
        / f64::from(u32::try_from(of).unwrap_or(u32::MAX));
    f64::from(level) * (share * FRAC_PI_2).sin()
}

fn near(sample: impl Into<f64>, expected: f64) -> bool {
    (sample.into() - expected).abs() <= f64::from(ROUNDING)
}

fn released(sent: &[u8], untouched: &[u8]) -> bool {
    let steps = |bytes: &[u8]| -> Vec<i16> {
        (bytes.as_chunks::<2>().0.iter())
            .map(|step| i16::from_le_bytes(*step))
            .collect()
    };
    let (sent, untouched) = (steps(sent), steps(untouched));
    let channels = vehicle_format().channels().samples_per_frame();
    sent.len() == untouched.len()
        && (sent.iter().zip(&untouched).enumerate()).all(|(index, (sent, level))| {
            near(*sent, rising(*level, index / channels + 1, HOLD_FRAMES))
        })
}

fn timestamps(effects: &[Effect]) -> Vec<Duration> {
    effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::Vehicle(VehicleAudioCommand::Frame { timestamp, .. }) => Some(*timestamp),
            _ => None,
        })
        .collect()
}

fn decisions(effects: Vec<Effect>) -> Vec<Effect> {
    effects
        .into_iter()
        .filter(|effect| !matches!(effect, Effect::Vehicle(VehicleAudioCommand::Frame { .. })))
        .collect()
}

fn halved(bytes: &[u8]) -> Vec<u8> {
    bytes
        .as_chunks::<12>()
        .0
        .iter()
        .flat_map(|pair| [pair[1], pair[2], pair[4], pair[5]])
        .collect()
}

fn rings(effects: &[Effect]) -> Vec<RingSize> {
    effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::App(_, AudioCall::Ring { size, .. }) => Some(*size),
            _ => None,
        })
        .collect()
}

struct Session<C: Converter = Halving> {
    audio: HostedAudio<MemoryRing, C>,
    now: Duration,
}

struct Player {
    stream: StreamId,
    size: RingSize,
    writer: Writer,
}

impl Player {
    fn played(&self) -> Played {
        self.writer
            .ring()
            .played()
            .unwrap_or_else(|| panic!("the played block is published"))
    }
}

impl Session {
    fn new(credit: NonZeroU32) -> Self {
        let session = Session::accepting(vehicle_formats(), credit);
        assert_eq!(
            session.offered,
            [Effect::App(APP, AudioCall::Offer(vehicle_format()))]
        );
        session.session
    }
}

struct Accepting<C: Converter> {
    session: Session<C>,
    offered: Vec<Effect>,
}

impl<C: Converter> Session<C> {
    fn accepting(formats: VehicleFormats, credit: NonZeroU32) -> Accepting<C> {
        let mut audio = HostedAudio::new(MEMORY);
        audio.vehicle(
            VehicleAudioEvent::FormatsAccepted { formats, credit },
            Duration::ZERO,
        );
        audio.follow(&BTreeSet::from([APP]), Duration::ZERO);
        let offered = audio.take_effects();
        Accepting {
            session: Self {
                audio,
                now: Duration::ZERO,
            },
            offered,
        }
    }

    fn effects(&mut self) -> Vec<Effect> {
        self.audio.take_effects()
    }

    fn vehicle(&mut self, event: VehicleAudioEvent) {
        self.audio.vehicle(event, self.now);
    }

    fn call(&mut self, player: &Player, call: StreamCall) {
        self.audio.call(player.stream, call, self.now);
    }

    fn open(&mut self, binding: BindingId, format: SentFormat, layer: MixLayer) -> Player {
        let Ok(opened) = self.audio.open(binding, format, layer, self.now) else {
            panic!("the stream opens");
        };
        let ring = MemoryRing::new(opened.size);
        self.audio.ring(opened.stream, ring.clone(), self.now);
        Player {
            stream: opened.stream,
            size: opened.size,
            writer: Writer::new(ring),
        }
    }

    fn advance(&mut self) -> Vec<Effect> {
        let Some(at) = self.audio.deadline() else {
            panic!("the vehicle plays a stream");
        };
        self.now = at;
        self.audio.advance(at);
        self.effects()
    }

    fn slot(&mut self) -> Vec<Effect> {
        let mut effects = self.advance();
        let sent = u32::try_from(frames(&effects).len()).unwrap_or_else(|_| panic!());
        self.vehicle(VehicleAudioEvent::CreditReturned(sent));
        effects.extend(self.effects());
        effects
    }

    fn move_ring(&mut self, player: &mut Player, size: RingSize) {
        let ring = MemoryRing::new(size);
        self.audio.ring(player.stream, ring.clone(), self.now);
        player.writer.move_into(ring);
    }
}

fn stored(position: u64) -> i64 {
    i64::try_from(position).unwrap_or_else(|_| panic!())
}

fn playing_from(written: u64, collects_rings: bool) -> (Session, Player, Vec<Effect>) {
    let mut session = Session::new(CREDIT);
    let mut player = session.open(APP, song(), MixLayer::Foreground);
    if collects_rings {
        session.call(&player, StreamCall::CollectRings);
    }
    player.writer.write_pattern(written);
    session.call(&player, StreamCall::Play);
    session.vehicle(VehicleAudioEvent::Focus(VehicleFocus::Gain));
    let first = session.slot();
    (session, player, first)
}

fn playing() -> (Session, Player) {
    let (session, player, _) = playing_from(4 * packet(), false);
    (session, player)
}

#[test]
fn start_plays_the_song_unchanged_once_the_vehicle_grants_the_focus() {
    let mut session = Session::new(CREDIT);
    let mut player = session.open(APP, song(), MixLayer::Foreground);
    assert_eq!(player.size.bytes(), start_size());
    player.writer.write_pattern(4 * packet());
    session.call(&player, StreamCall::Play);
    assert_eq!(
        session.effects(),
        [Effect::Vehicle(VehicleAudioCommand::RequestFocus)]
    );
    session.vehicle(VehicleAudioEvent::Focus(VehicleFocus::Gain));
    assert_eq!(
        session.effects(),
        [Effect::Vehicle(
            VehicleAudioCommand::Start(vehicle_format())
        )]
    );
    let first = session.slot();
    assert_eq!(
        frames(&first),
        [pattern(0, packet()), pattern(packet(), packet())]
    );
    assert_eq!(timestamps(&first), [Duration::ZERO, slot_length()]);
    let block = player.played();
    assert_eq!((block.position, block.advancing), (Position::START, true));
    let second = session.slot();
    assert_eq!(frames(&second), [pattern(2 * packet(), packet())]);
    assert_eq!(timestamps(&second), [2 * slot_length()]);
    assert_eq!(player.played().position, at(packet()));
}

#[test]
fn a_navigation_prompt_lowers_the_song_gradually_until_the_focus_returns() {
    let (mut session, mut player) = playing();
    let full = 10_000_i16;
    let tone: Vec<u8> = (0..packet() / 2).flat_map(|_| full.to_le_bytes()).collect();
    let left = |session: &mut Session, player: &mut Player| -> Vec<i16> {
        player.writer.write(&tone);
        frames(&session.slot())
            .concat()
            .as_chunks::<4>()
            .0
            .iter()
            .map(|frame| i16::from_le_bytes([frame[0], frame[1]]))
            .collect()
    };
    let level = |session: &mut Session, player: &mut Player| -> Vec<i16> {
        (0..2 * 1000 / 20)
            .flat_map(|_| left(session, player))
            .collect()
    };
    for _ in 0..2 {
        let _written_ahead = left(&mut session, &mut player);
    }
    session.vehicle(VehicleAudioEvent::Focus(VehicleFocus::Duck));
    assert_eq!(
        session.effects(),
        [Effect::App(APP, AudioCall::Focus(VehicleFocus::Duck))]
    );
    let ducked = level(&mut session, &mut player);
    let near = |sample: i16, level: i16| (i32::from(sample) - i32::from(level)).abs() <= 1;
    assert!(ducked.first().is_some_and(|first| near(*first, full)));
    assert!(ducked.is_sorted_by(|earlier, later| *later <= earlier + 2));
    assert!(
        ducked[ducked.len() / 2..]
            .iter()
            .all(|sample| near(*sample, full / 5))
    );
    session.vehicle(VehicleAudioEvent::Focus(VehicleFocus::Gain));
    assert_eq!(
        session.effects(),
        [Effect::App(APP, AudioCall::Focus(VehicleFocus::Gain))]
    );
    let restored = level(&mut session, &mut player);
    assert!(restored.is_sorted_by(|earlier, later| *later >= earlier - 2));
    assert_eq!(restored.last(), Some(&full));
    player.writer.write(&tone);
    assert_eq!(frames(&session.slot()), [tone]);
}

#[test]
fn a_pause_stops_the_vehicle_once_it_played_the_fade_and_keeps_the_focus() {
    let (mut session, mut player) = playing();
    assert_eq!(frames(&session.slot()), [pattern(2 * packet(), packet())]);
    session.call(&player, StreamCall::Pause);
    assert_eq!(session.effects(), NOTHING);
    assert_eq!(decisions(session.slot()), NOTHING);
    assert_eq!(decisions(session.slot()), NOTHING);
    let stopping = session.slot();
    assert_eq!(frames(&stopping), NO_FRAME);
    assert_eq!(
        decisions(stopping),
        [Effect::Vehicle(VehicleAudioCommand::Stop)]
    );
    let block = player.played();
    assert_eq!((block.position, block.advancing), (at(4 * packet()), false));
    assert_eq!(session.audio.deadline(), None);
    player.writer.write_pattern(2 * packet());
    session.call(&player, StreamCall::Play);
    assert_eq!(
        session.effects(),
        [Effect::Vehicle(
            VehicleAudioCommand::Start(vehicle_format())
        )]
    );
    let resumed = session.slot();
    let sent = frames(&resumed);
    assert_eq!(sent.len(), 2);
    assert!(released(&sent[0], &pattern(4 * packet(), packet())));
    assert_eq!(sent[1], pattern(5 * packet(), packet()));
    assert_eq!(
        timestamps(&resumed),
        [session.now, session.now + slot_length()]
    );
}

#[test]
fn the_end_of_the_song_drains_and_gives_the_vehicle_its_sound_back() {
    let (mut session, mut player) = playing();
    let two_minutes = 2 * 60 * 48_000 * 4;
    let mut decided = Vec::new();
    while player.writer.position() < two_minutes {
        player.writer.write_pattern(packet());
        decided.extend(decisions(session.slot()));
    }
    session.call(&player, StreamCall::End(Ok(at(two_minutes))));
    for _ in 0..4 {
        if session.audio.deadline().is_some() {
            decided.extend(decisions(session.slot()));
        }
    }
    assert_eq!(
        decided,
        [
            Effect::Vehicle(VehicleAudioCommand::Stop),
            Effect::Vehicle(VehicleAudioCommand::ReleaseFocus)
        ]
    );
    assert_eq!(session.audio.deadline(), None);
    let block = player.played();
    assert_eq!((block.position, block.advancing), (at(23_040_000), false));
}

#[test]
fn the_death_of_the_app_stops_the_vehicle_and_a_new_attach_offers_the_channel_again() {
    let (mut session, player) = playing();
    session.audio.follow(&BTreeSet::new(), session.now);
    assert_eq!(
        session.effects(),
        [
            Effect::Vehicle(VehicleAudioCommand::Stop),
            Effect::Vehicle(VehicleAudioCommand::ReleaseFocus)
        ]
    );
    assert_eq!(player.writer.ring().ended(), Some(StreamEnd::Gone));
    assert_eq!(session.audio.deadline(), None);
    session.call(&player, StreamCall::Play);
    assert_eq!(session.effects(), NOTHING);
    session.audio.follow(&BTreeSet::from([APP]), session.now);
    assert_eq!(
        session.effects(),
        [Effect::App(APP, AudioCall::Offer(vehicle_format()))]
    );
}

#[test]
fn a_vehicle_disconnect_withdraws_the_channel_and_unbinding_empties_the_record() {
    let (mut session, player) = playing();
    session.vehicle(VehicleAudioEvent::Ended);
    assert_eq!(session.effects(), [Effect::App(APP, AudioCall::Withdraw)]);
    assert_eq!(player.writer.ring().ended(), Some(StreamEnd::Gone));
    assert_eq!(session.audio.deadline(), None);
    session.audio.follow(&BTreeSet::new(), session.now);
    assert_eq!(session.effects(), NOTHING);
    let reopened = session
        .audio
        .open(APP, song(), MixLayer::Foreground, session.now);
    assert!(matches!(reopened, Err(Refusal::Gone)));
    session.audio.follow(&BTreeSet::from([APP]), session.now);
    assert_eq!(session.effects(), NOTHING);
}

#[test]
fn a_transient_loss_stops_the_vehicle_until_the_focus_returns() {
    let (mut session, _player) = playing();
    session.vehicle(VehicleAudioEvent::Focus(VehicleFocus::Transient));
    assert_eq!(
        session.effects(),
        [
            Effect::App(APP, AudioCall::Focus(VehicleFocus::Transient)),
            Effect::Vehicle(VehicleAudioCommand::Stop)
        ]
    );
    session.vehicle(VehicleAudioEvent::Focus(VehicleFocus::Gain));
    assert_eq!(
        session.effects(),
        [
            Effect::App(APP, AudioCall::Focus(VehicleFocus::Gain)),
            Effect::Vehicle(VehicleAudioCommand::Start(vehicle_format()))
        ]
    );
}

#[test]
fn a_loss_tells_the_app_and_gives_the_focus_back_until_it_plays_again() {
    let (mut session, player) = playing();
    session.vehicle(VehicleAudioEvent::Focus(VehicleFocus::Lost));
    assert_eq!(
        session.effects(),
        [
            Effect::App(APP, AudioCall::Focus(VehicleFocus::Lost)),
            Effect::Vehicle(VehicleAudioCommand::Stop),
            Effect::Vehicle(VehicleAudioCommand::ReleaseFocus)
        ]
    );
    session.call(&player, StreamCall::Play);
    assert_eq!(
        session.effects(),
        [Effect::Vehicle(VehicleAudioCommand::RequestFocus)]
    );
    session.vehicle(VehicleAudioEvent::Focus(VehicleFocus::Gain));
    assert_eq!(
        session.effects(),
        [
            Effect::App(APP, AudioCall::Focus(VehicleFocus::Gain)),
            Effect::Vehicle(VehicleAudioCommand::Start(vehicle_format()))
        ]
    );
}

#[test]
fn a_new_stream_of_the_app_replaces_its_earlier_stream() {
    let (mut session, first) = playing();
    let mut second = session.open(APP, song(), MixLayer::Foreground);
    assert_eq!(first.writer.ring().ended(), Some(StreamEnd::Replaced));
    assert_eq!(
        session.effects(),
        [Effect::Vehicle(VehicleAudioCommand::Stop)]
    );
    second.writer.write_pattern(2 * packet());
    session.call(&second, StreamCall::Play);
    assert_eq!(
        session.effects(),
        [Effect::Vehicle(
            VehicleAudioCommand::Start(vehicle_format())
        )]
    );
    assert_eq!(frames(&session.slot()).concat(), pattern(0, 2 * packet()));
}

#[test]
fn sends_no_packet_beyond_the_credit_of_the_vehicle() {
    let mut session = Session::new(NonZeroU32::MIN);
    let mut player = session.open(APP, song(), MixLayer::Foreground);
    player.writer.write_pattern(packet());
    session.call(&player, StreamCall::Play);
    session.vehicle(VehicleAudioEvent::Focus(VehicleFocus::Gain));
    assert_eq!(frames(&session.advance()), [pattern(0, packet())]);
    player.writer.write_pattern(packet());
    session.vehicle(VehicleAudioEvent::CreditReturned(1));
    let returned = session.effects();
    assert_eq!(frames(&returned), [pattern(packet(), packet())]);
    assert_eq!(timestamps(&returned), [slot_length()]);
    player.writer.write_pattern(packet());
    assert_eq!(frames(&session.advance()), NO_FRAME);
    session.vehicle(VehicleAudioEvent::CreditReturned(1));
    assert_eq!(
        frames(&session.effects()),
        [pattern(2 * packet(), packet())]
    );
}

#[test]
fn a_restarted_media_stream_waits_for_the_credit_of_the_packets_sent_before_the_stop() {
    let mut session = Session::new(NonZeroU32::MIN);
    let mut player = session.open(APP, song(), MixLayer::Foreground);
    player.writer.write_pattern(packet());
    session.call(&player, StreamCall::Play);
    session.vehicle(VehicleAudioEvent::Focus(VehicleFocus::Gain));
    assert_eq!(frames(&session.advance()), [pattern(0, packet())]);
    player.writer.write_pattern(packet());
    session.call(&player, StreamCall::Pause);
    session.vehicle(VehicleAudioEvent::CreditReturned(1));
    assert_eq!(frames(&session.effects()).len(), 1);
    assert_eq!(decisions(session.advance()), NOTHING);
    assert_eq!(
        decisions(session.advance()),
        [Effect::Vehicle(VehicleAudioCommand::Stop)]
    );
    player.writer.write_pattern(packet());
    session.call(&player, StreamCall::Play);
    assert_eq!(
        session.effects(),
        [Effect::Vehicle(
            VehicleAudioCommand::Start(vehicle_format())
        )]
    );
    assert_eq!(frames(&session.advance()), NO_FRAME);
    session.vehicle(VehicleAudioEvent::CreditReturned(1));
    let mut effects = session.effects();
    effects.extend(session.advance());
    let sent = frames(&effects);
    assert_eq!(sent.len(), 1);
    assert!(released(&sent[0], &pattern(2 * packet(), packet())));
    assert_eq!(player.played().position, at(2 * packet()));
}
