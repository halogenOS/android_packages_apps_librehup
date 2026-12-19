// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use librehup_aap_playback::{ClockReading, Playback, PlaybackEvent};
use librehup_aap_session::{Command, CommandKind};
use librehup_media_core::NowPlaying;
use librehup_projection_api::TransportKind;

use super::support::{
    CommandError, Harness, NOW, PLAYBACK_CHANNEL, TestError, TestResult, full_discovery,
    playback_channel,
};

fn no_media() -> Command {
    Command::new(Playback::of(
        NowPlaying::NoMedia,
        None,
        ClockReading {
            device: Duration::ZERO,
            session: NOW,
        },
    ))
}

fn discovered_with_playback() -> TestResult<Harness> {
    let mut harness = Harness::authenticated(TransportKind::Usb)?;
    let mut channels = full_discovery();
    channels.push(playback_channel(PLAYBACK_CHANNEL));
    harness.discover(&channels)?;
    Ok(harness)
}

fn assert_playback_unavailable(harness: &mut Harness) -> TestResult {
    assert!(matches!(
        harness.session.command(no_media(), NOW),
        Err(CommandError::ServiceUnavailable(kind)) if kind == CommandKind::of::<Playback>()
    ));
    assert!(harness.sent()?.is_empty());
    Ok(())
}

#[test]
fn a_listed_playback_service_opens_after_the_sensors_and_shows_the_track_once_open() -> TestResult {
    let mut harness = discovered_with_playback()?;
    let opened: Vec<u8> = harness
        .sent()?
        .iter()
        .filter(|message| message.id == 7)
        .map(|message| message.channel)
        .collect();
    assert_eq!(opened, [2, 4, PLAYBACK_CHANNEL, 3, 5, 6, 7, 8, 9]);
    assert!(matches!(
        harness.session.command(no_media(), NOW),
        Err(CommandError::ServiceNotReady(kind)) if kind == CommandKind::of::<Playback>()
    ));

    harness.open(PLAYBACK_CHANNEL)?;
    assert!(
        harness
            .session
            .take_events()
            .iter()
            .any(|event| matches!(event.get::<PlaybackEvent>(), Some(PlaybackEvent::Opened)))
    );
    let _reply = harness
        .session
        .command(no_media(), NOW)
        .map_err(|_| TestError::ExpectedFailure)?;

    let sent: Vec<(u8, u16)> = harness
        .sent()?
        .iter()
        .map(|message| (message.channel, message.id))
        .collect();
    assert_eq!(
        sent,
        [(PLAYBACK_CHANNEL, 0x8003), (PLAYBACK_CHANNEL, 0x8001)]
    );
    Ok(())
}

#[test]
fn a_vehicle_that_does_not_list_the_playback_service_makes_playback_unavailable() -> TestResult {
    let mut harness = Harness::authenticated(TransportKind::Usb)?;
    harness.discover(&full_discovery())?;
    drop(harness.sent()?);
    assert_playback_unavailable(&mut harness)
}

#[test]
fn a_refused_playback_open_makes_playback_unavailable() -> TestResult {
    let mut harness = discovered_with_playback()?;
    drop(harness.sent()?);
    harness.receive(PLAYBACK_CHANNEL, 8, &[8, 1], true)?;
    assert!(harness.session.take_events().iter().any(|event| matches!(
        event.get::<PlaybackEvent>(),
        Some(PlaybackEvent::OpenRefused)
    )));
    assert_playback_unavailable(&mut harness)
}
