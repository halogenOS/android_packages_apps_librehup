// SPDX-License-Identifier: GPL-3.0-only
use librehup_aap_control::{DriverPosition, Error, Event, ReceiverStatus, VehicleDescription};
use librehup_aap_protocol::{ChannelId, Message, Offer, Service};

use super::support::{
    TestResult, advance, control, expect_error, message, millis, open, plaintext, receive, running,
};

fn channel(id: u32) -> ChannelId {
    match ChannelId::advertised(id) {
        Some(channel) => channel,
        None => panic!("test channel must be valid"),
    }
}

#[test]
fn discovery_request_has_exact_identity_bytes_and_a_ten_second_deadline() -> TestResult {
    let mut service = control(|| 0);
    let (messages, events) = open(&mut service, millis(250))?;
    let body = [
        vec![34, 5],
        b"Pixel".to_vec(),
        vec![42, 5],
        b"Pixel".to_vec(),
        vec![50, 11, 10, 9],
        b"install-1".to_vec(),
    ]
    .concat();
    assert_eq!(messages, [Message::new(0, 5, false, true, body)]);
    assert_eq!(events, []);
    assert_eq!(service.deadline(), Some(millis(0)));
    assert_eq!(advance(&mut service, millis(5_000))?, (vec![], vec![]));
    assert_eq!(service.deadline(), Some(millis(15_000)));
    assert_eq!(advance(&mut service, millis(14_999))?, (vec![], vec![]));
    assert!(matches!(
        expect_error(advance(&mut service, millis(15_000))),
        Error::DiscoveryUnanswered
    ));
    assert_eq!(service.deadline(), None);
    Ok(())
}

#[test]
fn discovery_answer_preserves_records_and_describes_the_vehicle() -> TestResult {
    let mut service = control(|| 0);
    let _opened = open(&mut service, millis(100))?;
    let first = vec![8, 1, 26, 2, 99, 98];
    let second = vec![8, 2];
    let body = [
        vec![10, 6],
        first.clone(),
        vec![10, 2, 8, 0],
        vec![10, 3, 8, 128, 2],
        vec![10, 2],
        second.clone(),
        vec![10, 1, 8],
        vec![48, 1, 104, 5],
    ]
    .concat();
    let (messages, events) = receive(&mut service, &message(6, &body), millis(140))?;
    assert_eq!(messages, []);
    assert_eq!(
        events,
        [Event::Discovered {
            offers: vec![
                Offer {
                    channel: channel(1),
                    record: first,
                },
                Offer {
                    channel: channel(2),
                    record: second,
                },
            ],
            vehicle: VehicleDescription {
                driver_position: DriverPosition::Right,
                receiver_status: ReceiverStatus {
                    shows_clock: true,
                    shows_phone_signal: false,
                    shows_battery_level: true,
                },
            },
        }]
    );
    assert_eq!(service.deadline(), Some(millis(0)));
    assert_eq!(advance(&mut service, millis(5_000))?, (vec![], vec![]));
    assert_eq!(service.deadline(), Some(millis(6_000)));
    Ok(())
}

#[test]
fn absent_and_unknown_vehicle_description_values_stay_unknown() -> TestResult {
    for (body, expected) in [
        (vec![], DriverPosition::Unknown),
        (vec![48, 2], DriverPosition::Center),
        (vec![48, 9], DriverPosition::Unknown),
    ] {
        let mut service = control(|| 0);
        let _opened = open(&mut service, millis(0))?;
        let (messages, events) = receive(&mut service, &message(6, &body), millis(0))?;
        assert_eq!(messages, []);
        assert_eq!(
            events,
            [Event::Discovered {
                offers: vec![],
                vehicle: VehicleDescription {
                    driver_position: expected,
                    receiver_status: ReceiverStatus::default(),
                },
            }]
        );
    }
    Ok(())
}

#[test]
fn discovery_hide_clock_and_session_configuration_report_receiver_clock() -> TestResult {
    for (body, expected_shows_clock) in [
        (vec![96, 1], true),
        (vec![96, 0, 104, 1], true),
        (vec![96, 0], false),
        (vec![], false),
    ] {
        let mut service = control(|| 0);
        let (opened_messages, opened_events) = open(&mut service, millis(0))?;
        assert_eq!(opened_messages.len(), 1);
        assert_eq!(opened_events, []);
        let (messages, events) = receive(&mut service, &message(6, &body), millis(0))?;
        assert_eq!(messages, []);
        assert_eq!(
            events,
            [Event::Discovered {
                offers: vec![],
                vehicle: VehicleDescription {
                    driver_position: DriverPosition::Unknown,
                    receiver_status: ReceiverStatus {
                        shows_clock: expected_shows_clock,
                        shows_phone_signal: false,
                        shows_battery_level: false,
                    },
                },
            }]
        );
    }
    Ok(())
}

#[test]
fn plaintext_early_malformed_and_repeated_discovery_answers_are_fatal() -> TestResult {
    let mut early = control(|| 0);
    assert!(matches!(
        expect_error(receive(&mut early, &message(6, &[]), millis(0))),
        Error::UnexpectedDiscovery
    ));

    let mut plaintext_service = control(|| 0);
    let _opened = open(&mut plaintext_service, millis(0))?;
    assert!(matches!(
        expect_error(receive(
            &mut plaintext_service,
            &plaintext(6, &[]),
            millis(0)
        )),
        Error::PlaintextDiscovery
    ));

    let mut malformed = control(|| 0);
    let _opened = open(&mut malformed, millis(0))?;
    assert!(matches!(
        expect_error(receive(&mut malformed, &message(6, &[0xff]), millis(0))),
        Error::MalformedDiscovery(_)
    ));

    let mut repeated = control(|| 0);
    running(&mut repeated, millis(0))?;
    assert!(matches!(
        expect_error(receive(&mut repeated, &message(6, &[]), millis(0))),
        Error::UnexpectedDiscovery
    ));
    Ok(())
}
