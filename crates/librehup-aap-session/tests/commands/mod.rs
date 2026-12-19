// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use librehup_aap_control::Command as ControlCommand;
use librehup_aap_media::{
    AudioCommand, AudioDisableReason, AudioEvent, AudioSinkCommand, AudioSinkKind, MediaAudio,
    VideoCodec, VideoOffer,
};
use librehup_aap_session::{Command, CommandKind, Config, ConfigError};
use librehup_aap_vehicle_services::vehicle_services;
use librehup_projection_api::TransportKind;
use librehup_vehicle_data::vehicle_data_flow;

use super::support::{
    AUDIO_CHANNEL_FORMAT, CommandError, Harness, MEDIA_AUDIO_CHANNEL, NOW, TestError, TestResult,
    VIDEO_CHANNEL, focus, full_discovery, media_configuration, video_channel_with_codec,
};

#[test]
fn configuration_requires_an_encodable_video_offer_before_setup_starts() {
    assert!(matches!(
        Config::new(
            "phone",
            "installation",
            Vec::new(),
            vehicle_services(vehicle_data_flow().0)
        ),
        Err(ConfigError::NoEncodableVideo)
    ));
}

#[test]
fn focus_commands_before_discovery_are_not_reported_as_sent() -> TestResult {
    let mut harness = Harness::authenticated(TransportKind::Usb)?;
    drop(harness.sent()?);
    for command in [
        Command::new(ControlCommand::RequestAudioFocus),
        Command::new(ControlCommand::ReleaseAudioFocus),
        Command::new(ControlCommand::RequestNavigationFocus),
    ] {
        assert!(matches!(
            harness.session.command(command, NOW),
            Err(CommandError::ServiceNotReady(kind))
                if kind == CommandKind::of::<ControlCommand>()
        ));
    }
    assert!(harness.sent()?.is_empty());
    Ok(())
}

#[test]
fn selected_video_codec_matches_the_setup_message() -> TestResult {
    let mut harness =
        Harness::authenticated_with_encodable(TransportKind::Usb, VideoOffer::every().collect())?;
    harness.discover(&[video_channel_with_codec(VIDEO_CHANNEL, 0, 0, 7)])?;
    assert_eq!(harness.session.video_codec(), Some(VideoCodec::H265));
    drop(harness.sent()?);
    harness.open(VIDEO_CHANNEL)?;
    let sent = harness.sent()?;
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].id, 0x8000);
    assert_eq!(sent[0].body, [8, 7]);
    Ok(())
}

#[test]
fn rejected_audio_configuration_makes_later_commands_unavailable() -> TestResult {
    let mut harness = discovered()?;
    drop(harness.sent()?);
    harness.open(MEDIA_AUDIO_CHANNEL)?;
    drop(harness.sent()?);
    harness.receive(MEDIA_AUDIO_CHANNEL, 0x8003, &[8, 3], false)?;
    assert!(harness.session.take_events().iter().any(|event| matches!(
        AudioSinkKind::Media.event(event),
        Some(AudioEvent::Disabled(AudioDisableReason::Stream(_)))
    )));
    assert_media_commands_unavailable(&mut harness)
}

#[test]
fn failed_audio_acknowledgement_makes_later_commands_unavailable() -> TestResult {
    let mut harness = discovered()?;
    drop(harness.sent()?);
    harness.receive(0, 19, &focus(1), false)?;
    harness.open(MEDIA_AUDIO_CHANNEL)?;
    drop(harness.sent()?);
    harness.receive(MEDIA_AUDIO_CHANNEL, 0x8003, &media_configuration(), false)?;
    drop(harness.sent()?);
    harness.receive(MEDIA_AUDIO_CHANNEL, 0x8004, &[8, 1, 16, 1], false)?;
    assert!(harness.session.take_events().iter().any(|event| matches!(
        AudioSinkKind::Media.event(event),
        Some(AudioEvent::Disabled(AudioDisableReason::Stream(_)))
    )));
    assert_media_commands_unavailable(&mut harness)
}

#[test]
fn refused_audio_open_is_unavailable_instead_of_still_opening() -> TestResult {
    let mut harness = discovered()?;
    drop(harness.sent()?);
    harness.receive(MEDIA_AUDIO_CHANNEL, 8, &[8, 1], true)?;
    assert!(harness.session.take_events().iter().any(|event| matches!(
        AudioSinkKind::Media.event(event),
        Some(AudioEvent::Disabled(AudioDisableReason::OpenRefused))
    )));
    assert_media_commands_unavailable(&mut harness)
}

#[test]
fn releasing_focus_cancels_a_pending_gain_retry() -> TestResult {
    let mut harness = discovered()?;
    drop(harness.sent()?);
    harness.session.advance(NOW)?;
    let _reply = harness
        .session
        .command(Command::new(ControlCommand::RequestAudioFocus), NOW)
        .map_err(|_| TestError::ExpectedFailure)?;
    let sent = harness.sent()?;
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].body, [8, 1]);
    assert_eq!(
        harness.session.next_deadline(),
        Some(Duration::from_millis(600))
    );

    let _reply = harness
        .session
        .command(Command::new(ControlCommand::ReleaseAudioFocus), NOW)
        .map_err(|_| TestError::ExpectedFailure)?;
    let sent = harness.sent()?;
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].body, [8, 4]);
    assert_eq!(
        harness.session.next_deadline(),
        Some(Duration::from_millis(1_100))
    );
    harness.session.advance(Duration::from_millis(600))?;
    assert!(harness.sent()?.is_empty());
    Ok(())
}

fn discovered() -> TestResult<Harness> {
    let mut harness = Harness::authenticated(TransportKind::Usb)?;
    harness.discover(&full_discovery())?;
    Ok(harness)
}

fn assert_media_commands_unavailable(harness: &mut Harness) -> TestResult {
    drop(harness.sent()?);
    for command in [
        AudioSinkKind::Media.command(AudioCommand::Frame {
            timestamp: Duration::ZERO,
            bytes: vec![1],
        }),
        AudioSinkKind::Media.command(AudioCommand::CodecConfiguration { bytes: vec![2] }),
    ] {
        assert!(matches!(
            harness.session.command(command, NOW),
            Err(CommandError::ServiceUnavailable(kind))
                if kind == CommandKind::of::<AudioSinkCommand<MediaAudio>>()
        ));
    }
    assert!(harness.sent()?.is_empty());
    Ok(())
}

#[test]
fn start_and_stop_audio_reach_the_named_sink() -> TestResult {
    let mut harness = discovered()?;
    drop(harness.sent()?);
    harness.receive(0, 19, &focus(1), false)?;
    harness.open(MEDIA_AUDIO_CHANNEL)?;
    drop(harness.sent()?);
    harness.receive(MEDIA_AUDIO_CHANNEL, 0x8003, &media_configuration(), false)?;
    drop(harness.sent()?);
    for (command, id) in [
        (
            AudioSinkKind::Media.command(AudioCommand::Start(AUDIO_CHANNEL_FORMAT)),
            0x8001,
        ),
        (AudioSinkKind::Media.command(AudioCommand::Stop), 0x8002),
    ] {
        let _reply = harness
            .session
            .command(command, NOW)
            .map_err(|_| TestError::ExpectedFailure)?;
        let sent = harness.sent()?;
        assert_eq!(sent.len(), 1);
        assert_eq!((sent[0].channel, sent[0].id), (MEDIA_AUDIO_CHANNEL, id));
    }
    Ok(())
}
