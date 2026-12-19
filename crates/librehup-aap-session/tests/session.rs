// SPDX-License-Identifier: GPL-3.0-only
mod commands;
mod playback;
mod registry;
mod relays;
mod support;

use std::time::Duration;

use librehup_aap_control::{
    AudioFocus, Command as ControlCommand, NavigationFocus, SessionEnd, ShutdownReason,
    VehicleDescription,
};
use librehup_aap_input::{Event as InputEvent, Position, TouchAction};
use librehup_aap_media::{
    AudioCommand, AudioEvent, AudioSinkCommand, AudioSinkKind, MediaAudio, VideoCommand,
    VideoEvent, VideoOffer, Writability,
};
use librehup_aap_session::{Authenticated, Command, CommandKind, Config, VideoFailure};
use librehup_aap_vehicle_services::vehicle_services;
use librehup_aap_wireless::{BluetoothEvent, WifiProjectionEvent};
use librehup_projection_api::{ConnectionState, ProjectionSession, TransportKind};
use librehup_vehicle_data::{VehicleData, VehicleDataState, vehicle_data_flow};
use support::{
    BLUETOOTH_CHANNEL, CommandError, GUIDANCE_AUDIO_CHANNEL, Harness, INPUT_CHANNEL,
    MEDIA_AUDIO_CHANNEL, NOW, SENSOR_CHANNEL, SYSTEM_AUDIO_CHANNEL, SessionError, TestError,
    TestResult, VIDEO_CHANNEL, WIFI_CHANNEL, described_discovery_response, focus, full_discovery,
    input_channel, media_configuration, speed_batch, touch_report, video_channel, wifi_credentials,
};

fn discovered(kind: TransportKind) -> TestResult<Harness> {
    let mut harness = Harness::authenticated(kind)?;
    harness.discover(&full_discovery())?;
    Ok(harness)
}

fn start_video(harness: &mut Harness) -> TestResult {
    harness.open(VIDEO_CHANNEL)?;
    drop(harness.sent()?);
    harness.receive(VIDEO_CHANNEL, 0x8003, &media_configuration(), false)?;
    harness.receive(VIDEO_CHANNEL, 0x8008, &focus(1), false)?;
    let sent = harness.sent()?;
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].channel, VIDEO_CHANNEL);
    assert_eq!(sent[0].id, 0x8001);
    assert_eq!(sent[0].body, [8, 0, 16, 0]);
    Ok(())
}

#[test]
fn a_session_reports_once_that_the_vehicle_accepted_its_identity() -> TestResult {
    let mut harness = Harness::authenticated(TransportKind::Wireless)?;
    let accepted = |events: &[librehup_aap_session::Event]| {
        (events.iter())
            .filter(|event| event.get::<Authenticated>().is_some())
            .count()
    };

    assert_eq!(accepted(&harness.session.take_events()), 1);
    harness.discover(&full_discovery())?;
    assert_eq!(accepted(&harness.session.take_events()), 0);
    Ok(())
}

#[test]
fn discovery_releases_focus_opens_in_legacy_order_and_requests_navigation() -> TestResult {
    let mut harness = Harness::authenticated(TransportKind::Usb)?;
    let body = described_discovery_response(&full_discovery(), 1, 7);
    harness.receive(0, 6, &body, false)?;
    assert!(harness.session.take_events().iter().any(|event| matches!(
        event.get::<VehicleDescription>(),
        Some(vehicle)
            if vehicle.driver_position == librehup_aap_control::DriverPosition::Right
                && vehicle.receiver_status.shows_clock
                && vehicle.receiver_status.shows_phone_signal
                && vehicle.receiver_status.shows_battery_level
    )));
    let sent = harness.sent()?;
    assert_eq!(sent.len(), 10);
    assert_eq!((sent[0].channel, sent[0].id), (0, 18));
    assert_eq!(sent[0].body, [8, 4]);
    let order = [2, 4, 3, 5, 6, 7, 8, 9];
    for (message, channel) in sent[1..9].iter().zip(order) {
        assert_eq!(message.channel, channel);
        assert_eq!(message.flags, 0x0f);
        assert_eq!(message.id, 7);
        assert_eq!(message.body, [8, 0, 16, channel]);
    }
    assert_eq!((sent[9].channel, sent[9].id), (0, 13));
    assert_eq!(sent[9].body, [8, 2]);
    assert!(matches!(
        harness.session.projection().state(),
        ConnectionState::Connecting { .. }
    ));
    Ok(())
}

#[test]
fn video_start_drives_projection_and_geometry_reaches_touch_input() -> TestResult {
    for kind in [TransportKind::Usb, TransportKind::Wireless] {
        let mut harness = discovered(kind)?;
        drop(harness.sent()?);
        harness.open(INPUT_CHANNEL)?;
        drop(harness.sent()?);
        harness.receive(INPUT_CHANNEL, 0x8003, &[8, 0], false)?;
        start_video(&mut harness)?;
        assert!(matches!(
            harness.session.projection().state(),
            ConnectionState::Projecting { session }
                if session.transport().kind() == kind
        ));

        harness.receive(INPUT_CHANNEL, 0x8001, &touch_report(7, 0, 0), false)?;
        let events = harness.session.take_events();
        let expected_position = Position {
            x: 20.0 / 1_280.0,
            y: 10.0 / 720.0,
        };
        assert!(events.iter().any(|event| matches!(
            event.get::<InputEvent>(),
            Some(InputEvent::Pointer(pointer))
                if pointer.action == TouchAction::Down
                    && pointer.pointer_id == 7
                    && pointer.position == expected_position
        )));

        harness.receive(VIDEO_CHANNEL, 0x8008, &focus(2), false)?;
        let events = harness.session.take_events();
        assert!(events.iter().any(|event| matches!(
            event.get::<InputEvent>(),
            Some(InputEvent::Pointer(pointer))
                if pointer.action == TouchAction::Cancel && pointer.pointer_id == 7
        )));
        assert!(events.iter().any(|event| matches!(
            event.get::<VideoEvent>(),
            Some(VideoEvent::WritabilityChanged(Writability::Stopped))
        )));
    }
    Ok(())
}

#[test]
fn audio_focus_is_deferred_until_open_and_commands_stay_on_their_sink() -> TestResult {
    let mut harness = discovered(TransportKind::Wireless)?;
    drop(harness.sent()?);
    harness.receive(0, 19, &focus(1), false)?;
    assert!(harness.sent()?.is_empty());

    for (channel, sink) in [
        (MEDIA_AUDIO_CHANNEL, AudioSinkKind::Media),
        (GUIDANCE_AUDIO_CHANNEL, AudioSinkKind::Guidance),
        (SYSTEM_AUDIO_CHANNEL, AudioSinkKind::System),
    ] {
        harness.open(channel)?;
        let setup = harness.sent()?;
        assert_eq!(setup.len(), 1);
        assert_eq!(setup[0].id, 0x8000);
        harness.receive(channel, 0x8003, &media_configuration(), false)?;
        harness.start_audio(sink)?;
        let started = harness.sent()?;
        assert_eq!(started.len(), 1);
        assert_eq!(started[0].channel, channel);
        assert_eq!(started[0].id, 0x8001);
        assert_eq!(started[0].body, [8, 1, 16, 0]);
    }

    let _reply = harness
        .session
        .command(
            AudioSinkKind::Media.command(AudioCommand::Frame {
                timestamp: Duration::from_micros(1),
                bytes: vec![9],
            }),
            NOW,
        )
        .map_err(|_| TestError::ExpectedFailure)?;
    let _reply = harness
        .session
        .command(
            AudioSinkKind::Guidance.command(AudioCommand::CodecConfiguration { bytes: vec![8] }),
            NOW,
        )
        .map_err(|_| TestError::ExpectedFailure)?;
    let _reply = harness
        .session
        .command(
            AudioSinkKind::System.command(AudioCommand::Frame {
                timestamp: Duration::ZERO,
                bytes: vec![7],
            }),
            NOW,
        )
        .map_err(|_| TestError::ExpectedFailure)?;
    let sent = harness.sent()?;
    assert_eq!(sent.len(), 3);
    assert_eq!((sent[0].channel, sent[0].id), (5, 0));
    assert_eq!(sent[0].body, [0, 0, 0, 0, 0, 0, 0, 1, 9]);
    assert_eq!((sent[1].channel, sent[1].id), (6, 1));
    assert_eq!(sent[1].body, [8]);
    assert_eq!((sent[2].channel, sent[2].id), (7, 0));

    harness.receive(0, 19, &focus(3), false)?;
    let events = harness.session.take_events();
    assert!(
        events
            .iter()
            .any(|event| matches!(event.get::<AudioFocus>(), Some(AudioFocus::Loss)))
    );
    for sink in [
        AudioSinkKind::Media,
        AudioSinkKind::Guidance,
        AudioSinkKind::System,
    ] {
        assert!(events.iter().any(|event| matches!(
            sink.event(event),
            Some(AudioEvent::WritabilityChanged(Writability::Stopped))
        )));
    }
    Ok(())
}

#[test]
fn wireless_and_focus_events_reach_the_platform_and_sensor_values_the_vehicle_data() -> TestResult {
    let (vehicle_data, mut subscriber) = vehicle_data_flow();
    let config = Config::new(
        "test-phone",
        "test-installation",
        VideoOffer::every().collect(),
        vehicle_services(vehicle_data),
    )?;
    let mut harness = Harness::authenticated_with_config(TransportKind::Wireless, config)?;
    harness.discover(&full_discovery())?;
    drop(harness.sent()?);
    for channel in [BLUETOOTH_CHANNEL, WIFI_CHANNEL, SENSOR_CHANNEL] {
        harness.open(channel)?;
        drop(harness.sent()?);
    }
    harness.receive(WIFI_CHANNEL, 0x8002, &wifi_credentials(), false)?;
    harness.receive(SENSOR_CHANNEL, 0x8002, &[8, 0], false)?;
    harness.receive(SENSOR_CHANNEL, 0x8002, &[8, 0], false)?;
    harness.receive(SENSOR_CHANNEL, 0x8003, &speed_batch(), false)?;
    harness.receive(0, 14, &focus(2), false)?;

    let events = harness.session.take_events();
    assert!(events.iter().any(|event| matches!(
        event.get::<BluetoothEvent>(),
        Some(BluetoothEvent::VehicleAddress(Some(address))) if address == "bt-address"
    )));
    assert!(events.iter().any(|event| matches!(
        event.get::<WifiProjectionEvent>(),
        Some(WifiProjectionEvent::AccessPoint(access_point))
            if access_point.bluetooth_address.as_deref() == Some("bt-address")
                && access_point.bssid.as_deref() == Some("bssid")
    )));
    assert!(matches!(
        subscriber.changed().map(|readings| readings.vitals),
        Some(VehicleDataState::Latest(VehicleData { speed: Some(speed), .. }))
            if (speed.kilometers_per_hour() - 45.0).abs() < 1e-9
    ));
    assert!(events.iter().any(|event| matches!(
        event.get::<NavigationFocus>(),
        Some(librehup_aap_control::NavigationFocus::Projected)
    )));
    assert!(!format!("{events:?}").contains("secret"));
    Ok(())
}

#[test]
fn absent_services_have_typed_command_results() -> TestResult {
    let mut harness = Harness::authenticated(TransportKind::Usb)?;
    harness.discover(&[video_channel(VIDEO_CHANNEL, 0, 0)])?;
    drop(harness.sent()?);
    assert!(matches!(
        harness.session.command(
            AudioSinkKind::Media.command(AudioCommand::Frame {

                timestamp: Duration::ZERO,
                bytes: vec![1],
            }),
            NOW,
        ),
        Err(CommandError::ServiceUnavailable(kind))
            if kind == CommandKind::of::<AudioSinkCommand<MediaAudio>>()
    ));
    assert!(matches!(
        harness.session.command(
            Command::new(VideoCommand::Frame {
                timestamp: Duration::ZERO,
                bytes: vec![1],
            }),
            NOW,
        ),
        Err(CommandError::ServiceNotReady(kind)) if kind == CommandKind::of::<VideoCommand>()
    ));
    let _reply = harness
        .session
        .command(Command::new(ControlCommand::RequestAudioFocus), NOW)
        .map_err(|_| TestError::ExpectedFailure)?;
    let _reply = harness
        .session
        .command(Command::new(ControlCommand::RequestNavigationFocus), NOW)
        .map_err(|_| TestError::ExpectedFailure)?;
    let sent = harness.sent()?;
    assert_eq!(sent.len(), 2);
    assert_eq!((sent[0].channel, sent[0].id), (0, 18));
    assert_eq!(sent[0].body, [8, 1]);
    assert_eq!((sent[1].channel, sent[1].id), (0, 13));
    assert_eq!(sent[1].body, [8, 2]);
    Ok(())
}

#[test]
fn missing_video_fails_the_projection_session() -> TestResult {
    let mut harness = Harness::authenticated(TransportKind::Usb)?;
    let result = harness.discover(&[input_channel(INPUT_CHANNEL)]);
    let Err(TestError::Failure(failure)) = result else {
        return Err(TestError::ExpectedFailure);
    };
    assert!(matches!(
        failure.error(),
        SessionError::Video(VideoFailure::NoSink(_))
    ));
    assert!(matches!(
        harness.session.projection().state(),
        ConnectionState::Failed { failure: stored, .. }
            if matches!(stored.error(), SessionError::Video(VideoFailure::NoSink(_)))
    ));
    assert!(harness.sent()?.is_empty());
    Ok(())
}

#[test]
fn refused_video_open_also_fails_instead_of_waiting_forever() -> TestResult {
    let mut harness = Harness::authenticated(TransportKind::Usb)?;
    harness.discover(&[video_channel(VIDEO_CHANNEL, 0, 0)])?;
    drop(harness.sent()?);
    let result = harness.receive(VIDEO_CHANNEL, 8, &[8, 1], true);
    let Err(TestError::Failure(failure)) = result else {
        return Err(TestError::ExpectedFailure);
    };
    assert!(matches!(
        failure.error(),
        SessionError::Video(VideoFailure::OpenRefused)
    ));
    assert!(matches!(
        harness.session.projection().state(),
        ConnectionState::Failed { .. }
    ));
    Ok(())
}

#[test]
fn session_exposes_and_advances_the_earliest_service_deadline() -> TestResult {
    let mut harness = Harness::authenticated(TransportKind::Usb)?;
    assert_eq!(harness.session.next_deadline(), Some(Duration::ZERO));
    harness.session.advance(NOW)?;
    assert_eq!(
        harness.session.next_deadline(),
        Some(Duration::from_millis(10_100))
    );
    harness.discover(&[video_channel(VIDEO_CHANNEL, 0, 0)])?;
    drop(harness.sent()?);
    harness.session.advance(NOW)?;
    assert_eq!(
        harness.session.next_deadline(),
        Some(Duration::from_millis(1_100))
    );
    Ok(())
}

#[test]
fn local_shutdown_ends_after_the_vehicle_answers() -> TestResult {
    let mut harness = Harness::authenticated(TransportKind::Usb)?;
    harness.discover(&[video_channel(VIDEO_CHANNEL, 0, 0)])?;
    drop(harness.sent()?);
    harness
        .session
        .shutdown(NOW)
        .map_err(|_| TestError::ExpectedFailure)?;
    let sent = harness.sent()?;
    assert_eq!(sent.len(), 1);
    assert_eq!((sent[0].channel, sent[0].id), (0, 15));
    assert_eq!(sent[0].body, [8, 1]);

    harness.receive(0, 16, &[8, 0], false)?;
    assert!(matches!(
        harness.session.projection().state(),
        ConnectionState::Idle
    ));
    assert!(harness.session.take_events().iter().any(|event| matches!(
        event.get::<SessionEnd>(),
        Some(SessionEnd::ShutdownResponse)
    )));
    assert!(matches!(
        harness.session.shutdown(NOW),
        Err(CommandError::SessionEnded)
    ));
    Ok(())
}

#[test]
fn vehicle_shutdown_is_answered_and_stops_projection() -> TestResult {
    let mut harness = Harness::authenticated(TransportKind::Wireless)?;
    harness.discover(&[video_channel(VIDEO_CHANNEL, 0, 0)])?;
    drop(harness.sent()?);
    harness.receive(0, 15, &[8, 1], false)?;
    let sent = harness.sent()?;
    assert_eq!(sent.len(), 1);
    assert_eq!((sent[0].channel, sent[0].id), (0, 16));
    assert_eq!(sent[0].body, [8, 0]);
    assert!(matches!(
        harness.session.projection().state(),
        ConnectionState::Idle
    ));
    assert!(harness.session.take_events().iter().any(|event| matches!(
        event.get::<SessionEnd>(),
        Some(SessionEnd::VehicleRequest {
            reason: ShutdownReason::UserSelection,
        })
    )));
    Ok(())
}

#[test]
fn a_vehicle_without_optional_services_can_still_project() -> TestResult {
    let mut harness = Harness::authenticated(TransportKind::Wireless)?;
    harness.discover(&[video_channel(VIDEO_CHANNEL, 0, 0)])?;
    drop(harness.sent()?);
    start_video(&mut harness)?;
    assert!(matches!(
        harness.session.projection().state(),
        ConnectionState::Projecting { .. }
    ));
    assert!(harness.session.take_events().iter().any(|event| matches!(
        event.get::<VideoEvent>(),
        Some(VideoEvent::WritabilityChanged(Writability::Writable))
    )));
    let _reply = harness
        .session
        .command(
            Command::new(VideoCommand::Frame {
                timestamp: Duration::from_micros(2),
                bytes: vec![4, 5],
            }),
            NOW,
        )
        .map_err(|_| TestError::ExpectedFailure)?;
    let _reply = harness
        .session
        .command(
            Command::new(VideoCommand::CodecConfiguration { bytes: vec![6] }),
            NOW,
        )
        .map_err(|_| TestError::ExpectedFailure)?;
    let sent = harness.sent()?;
    assert_eq!(sent.len(), 2);
    assert_eq!((sent[0].channel, sent[0].id), (VIDEO_CHANNEL, 0));
    assert_eq!(sent[0].body, [0, 0, 0, 0, 0, 0, 0, 2, 4, 5]);
    assert_eq!((sent[1].channel, sent[1].id), (VIDEO_CHANNEL, 1));
    assert_eq!(sent[1].body, [6]);
    Ok(())
}

#[test]
fn the_reply_to_a_video_command_reports_whether_the_vehicle_can_receive_more_video() -> TestResult {
    let mut harness = Harness::authenticated(TransportKind::Wireless)?;
    harness.discover(&[video_channel(VIDEO_CHANNEL, 0, 0)])?;
    drop(harness.sent()?);
    start_video(&mut harness)?;
    let mut replies = Vec::new();
    for micros in 1..=4 {
        let reply = harness
            .session
            .command(
                Command::new(VideoCommand::Frame {
                    timestamp: Duration::from_micros(micros),
                    bytes: vec![1],
                }),
                NOW,
            )
            .map_err(|_| TestError::ExpectedFailure)?;
        replies.push(reply.video);
    }
    assert_eq!(
        replies,
        [
            Writability::Writable,
            Writability::Writable,
            Writability::Writable,
            Writability::CreditExhausted,
        ]
    );
    Ok(())
}
