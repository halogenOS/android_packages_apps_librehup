// SPDX-License-Identifier: GPL-3.0-only
use std::convert::Infallible;
use std::error::Error as StdError;
use std::time::Duration;

use librehup_aap_media::{MediaRegistration, VideoOffer};
use librehup_aap_playback::{ClockReading, Playback};
use librehup_aap_protocol::{ChannelId, Message, Offer, Outbox, Service};
use librehup_aap_registry::{Discovery, Error, Registration, ServiceCommand, ServiceEvent};
use librehup_aap_session::{Command, CommandKind, Config, ConfigError, Registrations};
use librehup_aap_vehicle_services::VehicleServiceError;
use librehup_media_core::NowPlaying;
use librehup_projection_api::TransportKind;

use super::support::{
    CommandError, Harness, NOW, PLAYBACK_CHANNEL, SessionError, TestError, TestResult,
    VIDEO_CHANNEL, playback_channel, video_channel,
};

const ECHO_MESSAGE: u16 = 0x8001;

#[derive(Debug)]
struct Echo(u8);

impl ServiceCommand for Echo {
    const SERVICE: &'static str = "echo service";
}

#[derive(Debug, Eq, PartialEq)]
struct Echoed(u8);

impl ServiceEvent for Echoed {}

struct EchoService;

impl Service for EchoService {
    type Command = Echo;
    type Event = Echoed;
    type Error = Infallible;

    fn opened(&mut self, _now: Duration, _out: &mut Outbox<Echoed>) -> Result<(), Infallible> {
        Ok(())
    }

    fn refused(&mut self, _out: &mut Outbox<Echoed>) {}

    fn receive(
        &mut self,
        _message: &Message,
        _now: Duration,
        _out: &mut Outbox<Echoed>,
    ) -> Result<(), Infallible> {
        Ok(())
    }

    fn command(
        &mut self,
        Echo(byte): Echo,
        _now: Duration,
        out: &mut Outbox<Echoed>,
    ) -> Result<(), Infallible> {
        out.send(ECHO_MESSAGE, vec![byte]);
        out.emit(Echoed(byte));
        Ok(())
    }
}

struct EchoRegistration {
    channel: u8,
    listed: bool,
}

impl EchoRegistration {
    const fn on(channel: u8) -> Self {
        Self {
            channel,
            listed: true,
        }
    }

    fn select(&self, offers: &[Offer]) -> Option<(ChannelId, EchoService)> {
        offers
            .iter()
            .find(|offer| offer.channel.number() == self.channel)
            .map(|offer| (offer.channel, EchoService))
    }
}

impl<E: From<Infallible> + StdError + 'static> Registration<E> for EchoRegistration {
    fn commands(&self) -> Vec<CommandKind> {
        self.listed
            .then(CommandKind::of::<Echo>)
            .into_iter()
            .collect()
    }

    fn open(&mut self, discovery: &mut Discovery<'_, E>) -> Result<(), Error<E>> {
        discovery.open_offered(|offers| self.select(offers))
    }
}

fn config_with(
    registrations: Registrations<VehicleServiceError>,
) -> Result<Config<VehicleServiceError>, ConfigError> {
    Config::new(
        "test-phone",
        "test-installation",
        VideoOffer::every().collect(),
        registrations,
    )
}

fn harness_with(registrations: Registrations<VehicleServiceError>) -> TestResult<Harness> {
    let config = config_with(registrations.then(MediaRegistration))?;
    Harness::authenticated_with_config(TransportKind::Usb, config)
}

fn echo_harness() -> TestResult<Harness> {
    harness_with(Registrations::new().then(EchoRegistration::on(PLAYBACK_CHANNEL)))
}

fn opened_channels(harness: &mut Harness) -> TestResult<Vec<u8>> {
    Ok(harness
        .sent()?
        .iter()
        .filter(|message| message.id == 7)
        .map(|message| message.channel)
        .collect())
}

#[test]
fn a_registered_service_opens_on_its_offer_and_receives_the_commands_of_its_type() -> TestResult {
    let mut harness = echo_harness()?;
    harness.discover(&[
        video_channel(VIDEO_CHANNEL, 0, 0),
        playback_channel(PLAYBACK_CHANNEL),
    ])?;
    assert_eq!(
        opened_channels(&mut harness)?,
        [PLAYBACK_CHANNEL, VIDEO_CHANNEL]
    );
    assert!(matches!(
        harness.session.command(Command::new(Echo(1)), NOW),
        Err(CommandError::ServiceNotReady(kind)) if kind == CommandKind::of::<Echo>()
    ));

    harness.open(PLAYBACK_CHANNEL)?;
    drop(harness.sent()?);
    drop(harness.session.take_events());
    let _reply = harness
        .session
        .command(Command::new(Echo(5)), NOW)
        .map_err(|_| TestError::ExpectedFailure)?;
    let sent = harness.sent()?;
    assert_eq!(sent.len(), 1);
    assert_eq!(
        (sent[0].channel, sent[0].id, sent[0].body.as_slice()),
        (PLAYBACK_CHANNEL, ECHO_MESSAGE, [5].as_slice())
    );
    let events = harness.session.take_events();
    assert_eq!(
        events
            .iter()
            .filter_map(|event| event.get::<Echoed>())
            .collect::<Vec<_>>(),
        [&Echoed(5)]
    );
    Ok(())
}

#[test]
fn a_command_for_a_service_not_offered_by_the_vehicle_is_unavailable() -> TestResult {
    let mut harness = echo_harness()?;
    harness.discover(&[video_channel(VIDEO_CHANNEL, 0, 0)])?;
    drop(harness.sent()?);
    assert!(matches!(
        harness.session.command(Command::new(Echo(1)), NOW),
        Err(CommandError::ServiceUnavailable(kind)) if kind == CommandKind::of::<Echo>()
    ));
    assert!(harness.sent()?.is_empty());
    Ok(())
}

#[test]
fn an_offer_whose_service_is_not_registered_stays_closed_and_its_commands_are_not_accepted()
-> TestResult {
    let mut harness = harness_with(Registrations::new())?;
    let playback = || {
        Command::new(Playback::of(
            NowPlaying::NoMedia,
            None,
            ClockReading {
                device: Duration::ZERO,
                session: NOW,
            },
        ))
    };
    assert!(matches!(
        harness.session.command(playback(), NOW),
        Err(CommandError::NotAccepted(kind)) if kind == CommandKind::of::<Playback>()
    ));
    harness.discover(&[
        video_channel(VIDEO_CHANNEL, 0, 0),
        playback_channel(PLAYBACK_CHANNEL),
    ])?;
    assert_eq!(opened_channels(&mut harness)?, [VIDEO_CHANNEL]);
    assert!(matches!(
        harness.session.command(playback(), NOW),
        Err(CommandError::NotAccepted(kind)) if kind == CommandKind::of::<Playback>()
    ));
    Ok(())
}

#[test]
fn two_services_that_accept_the_same_type_of_command_are_rejected_by_the_config() {
    let result = config_with(
        Registrations::new()
            .then(EchoRegistration::on(PLAYBACK_CHANNEL))
            .then(EchoRegistration::on(PLAYBACK_CHANNEL + 1))
            .then(MediaRegistration),
    );
    assert!(matches!(
        result,
        Err(ConfigError::CommandKindTaken(kind)) if kind == CommandKind::of::<Echo>()
    ));
}

#[test]
fn a_config_without_a_service_for_the_video_is_rejected() {
    let result = config_with(Registrations::new().then(EchoRegistration::on(PLAYBACK_CHANNEL)));
    assert!(matches!(result, Err(ConfigError::NoVideoService)));
}

#[test]
fn a_service_opened_for_commands_that_its_registration_does_not_list_fails_the_session()
-> TestResult {
    let mut harness = harness_with(Registrations::new().then(EchoRegistration {
        channel: PLAYBACK_CHANNEL,
        listed: false,
    }))?;
    let result = harness.discover(&[
        video_channel(VIDEO_CHANNEL, 0, 0),
        playback_channel(PLAYBACK_CHANNEL),
    ]);
    let Err(TestError::Failure(failure)) = result else {
        return Err(TestError::ExpectedFailure);
    };
    assert!(matches!(
        failure.error(),
        SessionError::UnexpectedService(kind) if *kind == CommandKind::of::<Echo>()
    ));
    Ok(())
}
