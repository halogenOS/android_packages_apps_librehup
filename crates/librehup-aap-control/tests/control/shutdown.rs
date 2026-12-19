// SPDX-License-Identifier: GPL-3.0-only
use librehup_aap_control::{Command, Error, Event, SessionEnd, ShutdownReason};
use librehup_aap_protocol::{Message, Service};

use super::support::{
    TestResult, advance, command, control, expect_error, message, millis, open, plaintext, receive,
    running,
};

#[test]
fn device_shutdown_is_sent_once_and_its_response_ends_the_session() -> TestResult {
    let mut service = control(|| 0);
    running(&mut service, millis(0))?;
    assert_eq!(
        command(&mut service, Command::Shutdown, millis(100))?,
        (vec![Message::new(0, 15, false, true, vec![8, 1])], vec![],)
    );
    assert_eq!(
        command(&mut service, Command::Shutdown, millis(200))?,
        (vec![], vec![])
    );
    assert_eq!(
        receive(&mut service, &message(16, &[8, 0]), millis(300))?,
        (
            vec![],
            vec![Event::SessionEnded(SessionEnd::ShutdownResponse)],
        )
    );
    assert_eq!(service.deadline(), None);
    assert_eq!(
        receive(&mut service, &message(11, &[1]), millis(400))?,
        (vec![], vec![])
    );
    Ok(())
}

#[test]
fn shutdown_response_without_a_request_is_ignored_and_plaintext_is_accepted() -> TestResult {
    let mut unsolicited = control(|| 0);
    running(&mut unsolicited, millis(0))?;
    assert_eq!(
        receive(&mut unsolicited, &message(16, &[8, 0]), millis(0))?,
        (vec![], vec![])
    );

    let mut stopping = control(|| 0);
    running(&mut stopping, millis(0))?;
    let _stop = command(&mut stopping, Command::Shutdown, millis(0))?;
    assert_eq!(
        receive(&mut stopping, &plaintext(16, &[8, 0]), millis(0))?,
        (
            vec![],
            vec![Event::SessionEnded(SessionEnd::ShutdownResponse)],
        )
    );
    assert_eq!(stopping.deadline(), None);
    Ok(())
}

#[test]
fn vehicle_shutdown_is_answered_with_its_encryption_and_reason() -> TestResult {
    for encrypted in [false, true] {
        for (body, reason) in [
            (&[8, 1][..], ShutdownReason::UserSelection),
            (&[8, 2][..], ShutdownReason::Unknown),
            (&[][..], ShutdownReason::Unknown),
            (&[0xff][..], ShutdownReason::Unknown),
        ] {
            let mut service = control(|| 0);
            running(&mut service, millis(0))?;
            let request = if encrypted {
                message(15, body)
            } else {
                plaintext(15, body)
            };
            assert_eq!(
                receive(&mut service, &request, millis(0))?,
                (
                    vec![Message::new(0, 16, false, encrypted, vec![8, 0])],
                    vec![Event::SessionEnded(SessionEnd::VehicleRequest { reason })],
                )
            );
            assert_eq!(service.deadline(), None);
        }
    }
    Ok(())
}

#[test]
fn answered_post_shutdown_ping_is_followed_by_shutdown_timeout() -> TestResult {
    let mut service = control(|| 0);
    running(&mut service, millis(0))?;
    let _stop = command(&mut service, Command::Shutdown, millis(100))?;
    let (messages, events) = advance(&mut service, millis(1_000))?;
    assert_eq!(
        messages,
        [Message::new(0, 11, false, true, vec![8, 0xe8, 7, 16, 0],)]
    );
    assert_eq!(events, []);
    let _answer = receive(&mut service, &message(12, &[8, 0xe8, 7]), millis(1_500))?;
    assert!(matches!(
        expect_error(advance(&mut service, millis(2_000))),
        Error::ShutdownUnanswered
    ));
    Ok(())
}

#[test]
fn unanswered_post_shutdown_ping_ends_as_ping_failure() -> TestResult {
    let mut service = control(|| 0);
    running(&mut service, millis(0))?;
    let _stop = command(&mut service, Command::Shutdown, millis(100))?;
    let _ping = advance(&mut service, millis(1_000))?;
    assert!(matches!(
        expect_error(advance(&mut service, millis(2_000))),
        Error::PingUnanswered
    ));
    Ok(())
}

#[test]
fn stopping_before_open_is_local_and_stopping_during_discovery_uses_ping() -> TestResult {
    let mut idle = control(|| 0);
    assert_eq!(
        command(&mut idle, Command::Shutdown, millis(0))?,
        (vec![], vec![Event::SessionEnded(SessionEnd::LocalRequest)],)
    );

    let mut discovering = control(|| 0);
    let _opened = open(&mut discovering, millis(0))?;
    let _stop = command(&mut discovering, Command::Shutdown, millis(100))?;
    assert_eq!(discovering.deadline(), Some(millis(0)));
    assert_eq!(advance(&mut discovering, millis(100))?, (vec![], vec![]));
    assert_eq!(discovering.deadline(), Some(millis(1_100)));
    let (messages, events) = advance(&mut discovering, millis(1_100))?;
    assert_eq!(messages.iter().map(Message::id).collect::<Vec<_>>(), [11]);
    assert_eq!(events, []);
    Ok(())
}

#[test]
fn discovery_during_shutdown_is_ignored_without_stopping_the_ping_schedule() -> TestResult {
    let mut service = control(|| 0);
    let _opened = open(&mut service, millis(0))?;
    let _stop = command(&mut service, Command::Shutdown, millis(100))?;
    assert_eq!(
        receive(&mut service, &message(6, &[]), millis(200))?,
        (vec![], vec![])
    );
    assert_eq!(advance(&mut service, millis(200))?, (vec![], vec![]));
    assert_eq!(service.deadline(), Some(millis(1_200)));
    Ok(())
}

#[test]
fn a_ping_left_unanswered_before_shutdown_gives_the_vehicle_a_full_ping_interval() -> TestResult {
    let mut service = control(|| 0);
    running(&mut service, millis(0))?;
    let _unanswered = advance(&mut service, millis(1_000))?;
    let _stop = command(&mut service, Command::Shutdown, millis(1_990))?;
    let (messages, events) = advance(&mut service, millis(2_000))?;
    assert_eq!(
        messages,
        [Message::new(0, 11, false, true, vec![8, 0xd0, 15, 16, 0],)]
    );
    assert_eq!(events, []);
    assert!(matches!(
        expect_error(advance(&mut service, millis(3_000))),
        Error::PingUnanswered
    ));
    Ok(())
}
