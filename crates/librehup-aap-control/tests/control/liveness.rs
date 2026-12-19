// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use librehup_aap_control::{Command, Error, Event};
use librehup_aap_protocol::{Message, Service};

use super::support::{
    TestResult, advance, command, control, expect_error, message, millis, plaintext, receive,
    running,
};

#[test]
fn pings_start_one_second_after_discovery_and_go_on_while_unanswered() -> TestResult {
    let mut service = control(|| 0);
    running(&mut service, millis(0))?;
    assert_eq!(service.deadline(), Some(millis(1_000)));
    assert_eq!(advance(&mut service, millis(999))?, (vec![], vec![]));

    let (messages, events) = advance(&mut service, millis(1_000))?;
    assert_eq!(
        messages,
        [Message::new(0, 11, false, true, vec![8, 0xe8, 7, 16, 0],)]
    );
    assert_eq!(events, []);
    assert_eq!(service.deadline(), Some(millis(2_000)));

    assert_eq!(
        receive(&mut service, &message(12, &[8, 0]), millis(1_500))?,
        (vec![], vec![])
    );
    assert_eq!(
        receive(&mut service, &message(12, &[0xff]), millis(1_500))?,
        (vec![], vec![])
    );
    assert_eq!(
        receive(&mut service, &plaintext(12, &[8, 0]), millis(1_500),)?,
        (vec![], vec![])
    );
    let (messages, events) = advance(&mut service, millis(2_000))?;
    assert_eq!(
        messages,
        [Message::new(0, 11, false, true, vec![8, 0xd0, 15, 16, 0],)]
    );
    assert_eq!(events, []);
    Ok(())
}

#[test]
fn a_matching_ping_answer_allows_the_next_ping() -> TestResult {
    let mut service = control(|| 0);
    running(&mut service, millis(0))?;
    let _first = advance(&mut service, millis(1_000))?;
    assert_eq!(
        receive(&mut service, &message(12, &[8, 0xe8, 7]), millis(1_200))?,
        (vec![], vec![])
    );
    let (messages, events) = advance(&mut service, millis(2_000))?;
    assert_eq!(
        messages,
        [Message::new(0, 11, false, true, vec![8, 0xd0, 15, 16, 0],)]
    );
    assert_eq!(events, []);
    Ok(())
}

#[test]
fn a_plaintext_ping_answer_also_clears_the_outstanding_ping() -> TestResult {
    let mut service = control(|| 0);
    running(&mut service, millis(0))?;
    let _first = advance(&mut service, millis(1_000))?;
    assert_eq!(
        receive(&mut service, &plaintext(12, &[8, 0xe8, 7]), millis(1_200))?,
        (vec![], vec![])
    );
    let (messages, _) = advance(&mut service, millis(2_000))?;
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].id(), 11);
    Ok(())
}

#[test]
fn vehicle_ping_bodies_and_encryption_are_mirrored_without_decoding() -> TestResult {
    let mut service = control(|| 0);
    running(&mut service, millis(0))?;
    for encrypted in [false, true] {
        let request = if encrypted {
            message(11, &[0xff, 0, 7])
        } else {
            plaintext(11, &[0xff, 0, 7])
        };
        let (messages, events) = receive(&mut service, &request, millis(10))?;
        assert_eq!(
            messages,
            [Message::new(0, 12, false, encrypted, vec![0xff, 0, 7],)]
        );
        assert_eq!(events, []);
    }
    for id in 0..30 {
        assert!(service.accepts_plaintext(id));
    }
    Ok(())
}

#[test]
fn unknown_control_messages_and_connected_device_advisories_are_ignored() -> TestResult {
    let mut service = control(|| 0);
    running(&mut service, millis(0))?;
    assert_eq!(
        receive(&mut service, &message(21, &[0xff]), millis(0))?,
        (vec![], vec![])
    );
    assert_eq!(
        receive(&mut service, &plaintext(999, &[1, 2, 3]), millis(0))?,
        (vec![], vec![])
    );
    assert_eq!(service.deadline(), Some(millis(1_000)));
    Ok(())
}

#[test]
fn an_unrepresentable_ping_timestamp_is_a_typed_failure() -> TestResult {
    let mut service = control(|| 0);
    running(&mut service, millis(0))?;
    assert!(matches!(
        expect_error(advance(&mut service, Duration::MAX)),
        Error::TimestampOutOfRange(_)
    ));
    Ok(())
}

#[test]
fn session_failure_does_not_emit_a_normal_end_event() -> TestResult {
    let mut service = control(|| 0);
    running(&mut service, millis(0))?;
    let _stop = command(&mut service, Command::Shutdown, millis(100))?;
    let _ping = advance(&mut service, millis(1_000))?;
    assert!(matches!(
        expect_error(advance(&mut service, millis(2_000))),
        Error::PingUnanswered
    ));
    assert_eq!(advance(&mut service, millis(3_000))?, (vec![], vec![]));
    let (messages, events) = receive(&mut service, &message(21, &[]), millis(3_000))?;
    assert_eq!(messages, []);
    assert_eq!(events, Vec::<Event>::new());
    Ok(())
}
