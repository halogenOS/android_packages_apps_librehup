// SPDX-License-Identifier: GPL-3.0-only
mod service;
mod session;

use std::time::Duration;

use librehup_aap_protocol::{ChannelId, LinkError, Router, RouterError};
use service::CommandlessService;
use service::{
    Operation, ServiceEvent, SessionCommand, SessionEvent, TestService, adapt, adapt_commandless,
    answer_open, channel_id, milliseconds, router_with_control, sent_messages,
};

use super::support::{
    TestResult, authenticated_link, encrypted_message, expect_failure, plaintext_control_message,
    plaintext_message,
};

#[test]
fn control_opens_and_open_requests_follow_registration_order() -> TestResult {
    let (mut router, mut peer) = router_with_control(TestService::new(0))?;
    assert_eq!(
        router.take_events(),
        [SessionEvent(ServiceEvent::Opened(0))]
    );

    router.register(channel_id(2), adapt(TestService::new(2)))?;
    router.register(channel_id(9), adapt(TestService::new(9)))?;
    let sent = sent_messages(&mut router, &mut peer)?;
    assert_eq!(sent.len(), 2);
    for (message, number) in sent.iter().zip([2, 9]) {
        assert_eq!(message.channel, number);
        assert_eq!(message.flags, 0x0f);
        assert_eq!(message.id, 7);
        assert_eq!(message.body, [8, 0, 16, number]);
    }

    answer_open(&mut router, &mut peer, 2, &[8, 0])?;
    answer_open(&mut router, &mut peer, 9, &[8, 1])?;
    assert_eq!(
        router.take_events(),
        [
            SessionEvent(ServiceEvent::Opened(2)),
            SessionEvent(ServiceEvent::Refused(9)),
        ]
    );
    Ok(())
}

#[test]
fn missing_malformed_and_nonzero_open_statuses_refuse_the_service() -> TestResult {
    let (mut router, mut peer) = router_with_control(TestService::new(0))?;
    let _control_event = router.take_events();
    for number in [2, 3, 4] {
        router.register(channel_id(number), adapt(TestService::new(number)))?;
    }
    let _open_requests = router.take_output();
    answer_open(&mut router, &mut peer, 2, &[])?;
    answer_open(&mut router, &mut peer, 3, &[8])?;
    answer_open(&mut router, &mut peer, 4, &[8, 7])?;
    assert_eq!(
        router.take_events(),
        [
            SessionEvent(ServiceEvent::Refused(2)),
            SessionEvent(ServiceEvent::Refused(3)),
            SessionEvent(ServiceEvent::Refused(4)),
        ]
    );
    assert!(matches!(
        router.command(channel_id(2), SessionCommand::Service(1), Duration::ZERO),
        Err(RouterError::ChannelClosed(channel)) if channel == channel_id(2)
    ));
    Ok(())
}

#[test]
fn a_service_that_closes_its_channel_receives_nothing_more() -> TestResult {
    let (mut router, mut peer) = router_with_control(TestService::new(0))?;
    router.register(
        channel_id(2),
        adapt(TestService::new(2).closing_on_command()),
    )?;
    let _open_request = router.take_output();
    answer_open(&mut router, &mut peer, 2, &[8, 0])?;
    let _open_events = router.take_events();

    router.command(channel_id(2), SessionCommand::Service(1), Duration::ZERO)?;
    assert_eq!(
        router.take_events(),
        [SessionEvent(ServiceEvent::Command(2, 1))]
    );
    assert!(matches!(
        router.command(channel_id(2), SessionCommand::Service(2), Duration::ZERO),
        Err(RouterError::ChannelClosed(channel)) if channel == channel_id(2)
    ));
    let message = encrypted_message(&mut peer, 2, 0x8001, &[1])?;
    router.receive(&message, Duration::ZERO)?;
    assert_eq!(router.take_events(), []);
    Ok(())
}

#[test]
fn a_service_that_closes_its_channel_is_no_longer_advanced() -> TestResult {
    let (mut router, mut peer) = router_with_control(TestService::new(0))?;
    router.register(
        channel_id(2),
        adapt(TestService::at(2, milliseconds(2)).closing_on_command()),
    )?;
    let _open_request = router.take_output();
    answer_open(&mut router, &mut peer, 2, &[8, 0])?;
    assert_eq!(router.next_deadline(), Some(milliseconds(2)));

    router.command(channel_id(2), SessionCommand::Service(1), Duration::ZERO)?;
    let _command_events = router.take_events();
    assert_eq!(router.next_deadline(), None);
    router.advance(milliseconds(2))?;
    assert_eq!(router.take_events(), []);
    Ok(())
}

#[test]
fn duplicate_registration_does_not_replace_the_claimed_service() -> TestResult {
    let (mut router, mut peer) = router_with_control(TestService::new(0))?;
    let _control_event = router.take_events();
    router.register(channel_id(2), adapt(TestService::new(2)))?;
    assert!(matches!(
        router.register(
            channel_id(2),
            adapt(TestService::new(2).failing(Operation::Open))
        ),
        Err(RouterError::ChannelAlreadyClaimed(channel)) if channel == channel_id(2)
    ));
    assert_eq!(sent_messages(&mut router, &mut peer)?.len(), 1);
    answer_open(&mut router, &mut peer, 2, &[8, 0])?;
    assert_eq!(
        router.take_events(),
        [SessionEvent(ServiceEvent::Opened(2))]
    );
    Ok(())
}

#[test]
fn opening_and_open_channels_receive_messages_but_refused_and_unknown_do_not() -> TestResult {
    let (mut router, mut peer) = router_with_control(TestService::new(0))?;
    for number in [2, 3, 4] {
        router.register(channel_id(number), adapt(TestService::new(number)))?;
    }
    let _open_requests = router.take_output();
    answer_open(&mut router, &mut peer, 2, &[8, 0])?;
    answer_open(&mut router, &mut peer, 4, &[8, 1])?;
    let _open_events = router.take_events();

    let delivered = encrypted_message(&mut peer, 2, 0x8001, &[4, 5])?;
    let pending = encrypted_message(&mut peer, 3, 42, &[6])?;
    let refused = encrypted_message(&mut peer, 4, 42, &[7])?;
    let unknown = encrypted_message(&mut peer, 5, 42, &[8])?;
    router.receive(
        &[delivered, pending, refused, unknown].concat(),
        Duration::ZERO,
    )?;
    assert_eq!(
        router.take_events(),
        [
            SessionEvent(ServiceEvent::Received(2, 0x8001, vec![4, 5])),
            SessionEvent(ServiceEvent::Received(3, 42, vec![6])),
        ]
    );
    Ok(())
}

#[test]
fn forbidden_service_plaintext_fails_on_its_first_fragment() -> TestResult {
    let control = TestService::new(0).accepting_plaintext(11);
    let (mut router, mut peer) = router_with_control(control)?;
    router.register(channel_id(2), adapt(TestService::new(2)))?;
    let _open_request = router.take_output();
    answer_open(&mut router, &mut peer, 2, &[8, 0])?;
    let _open_events = router.take_events();

    let control_ping = plaintext_message(0, 11, &[1])?;
    router.receive(&control_ping, Duration::ZERO)?;
    assert_eq!(
        router.take_events(),
        [SessionEvent(ServiceEvent::Received(0, 11, vec![1]))]
    );

    let first = [2, 0x01, 0, 3, 0, 0, 0, 5, 0, 43, 1];
    assert!(matches!(
        expect_failure(router.receive(&first, Duration::ZERO))?,
        RouterError::PlaintextMessageRejected { channel, id: 43 } if channel == channel_id(2)
    ));
    assert_eq!(router.take_events(), []);
    assert!(matches!(
        expect_failure(router.receive(&[], Duration::ZERO))?,
        RouterError::RouterFailed
    ));
    assert!(matches!(
        expect_failure(router.command(channel_id(2), SessionCommand::Service(1), Duration::ZERO))?,
        RouterError::RouterFailed
    ));
    assert!(matches!(
        expect_failure(router.advance(Duration::ZERO))?,
        RouterError::RouterFailed
    ));
    assert_eq!(router.next_deadline(), None);
    Ok(())
}

#[test]
fn plaintext_is_rejected_on_pending_refused_and_unknown_channels() -> TestResult {
    for (channel, refused) in [(3, false), (4, true), (5, false)] {
        let (mut router, mut peer) = router_with_control(TestService::new(0))?;
        for number in [3, 4] {
            router.register(channel_id(number), adapt(TestService::new(number)))?;
        }
        let _open_requests = router.take_output();
        if refused {
            answer_open(&mut router, &mut peer, channel, &[8, 1])?;
        }
        let _events = router.take_events();
        let plaintext = plaintext_message(channel, 43, &[9])?;
        assert!(matches!(
            expect_failure(router.receive(&plaintext, Duration::ZERO))?,
            RouterError::PlaintextMessageRejected { channel: rejected, id: 43 }
                if rejected == channel_id(channel)
        ));
    }
    Ok(())
}

#[test]
fn control_frames_do_not_enter_open_service_namespaces() -> TestResult {
    let (mut router, mut peer) = router_with_control(TestService::new(0))?;
    router.register(channel_id(2), adapt(TestService::new(2)))?;
    let _open_request = router.take_output();
    answer_open(&mut router, &mut peer, 2, &[8, 0])?;
    let _events = router.take_events();

    for id in [0x8002, 0x8003, 0x8004] {
        let message = super::support::encrypted_control_message(&mut peer, 2, id, &[8, 0])?;
        router.receive(&message, Duration::ZERO)?;
    }
    assert_eq!(router.take_events(), []);
    Ok(())
}

#[test]
fn permitted_control_plaintext_reaches_the_control_service() -> TestResult {
    let control = [14, 19, 21, 999]
        .into_iter()
        .fold(TestService::new(0), TestService::accepting_plaintext);
    let (mut router, _peer) = router_with_control(control)?;
    let _opened = router.take_events();
    for id in [14, 19, 21, 999] {
        router.receive(&plaintext_message(0, id, &[1])?, Duration::ZERO)?;
    }
    assert_eq!(
        router.take_events(),
        [14, 19, 21, 999].map(|id| SessionEvent(ServiceEvent::Received(0, id, vec![1])))
    );

    let (mut router, _peer) = router_with_control(TestService::new(0))?;
    assert!(matches!(
        expect_failure(router.receive(&plaintext_message(0, 6, &[])?, Duration::ZERO))?,
        RouterError::PlaintextMessageRejected {
            channel: ChannelId::CONTROL,
            id: 6
        }
    ));
    Ok(())
}

#[test]
fn mismatched_commands_are_nonterminal_and_never_reach_either_service() -> TestResult {
    let (mut router, mut peer) = router_with_control(TestService::new(0))?;
    router.register(channel_id(2), adapt(TestService::new(2)))?;
    router.register(channel_id(3), adapt_commandless(CommandlessService))?;
    let _open_requests = router.take_output();
    answer_open(&mut router, &mut peer, 2, &[8, 0])?;
    answer_open(&mut router, &mut peer, 3, &[8, 0])?;
    let _events = router.take_events();

    for (channel, command) in [
        (2, SessionCommand::Commandless),
        (3, SessionCommand::Service(7)),
    ] {
        assert!(matches!(
            router.command(channel_id(channel), command, Duration::ZERO),
            Err(RouterError::CommandMismatch(rejected)) if rejected == channel_id(channel)
        ));
        assert_eq!(router.take_events(), []);
        assert_eq!(router.take_output(), []);
    }
    router.command(channel_id(2), SessionCommand::Service(7), Duration::ZERO)?;
    assert_eq!(
        router.take_events(),
        [SessionEvent(ServiceEvent::Command(2, 7))]
    );
    Ok(())
}

#[test]
fn commands_and_due_services_run_in_order() -> TestResult {
    let (mut router, mut peer) = router_with_control(TestService::at(0, milliseconds(4)))?;
    router.register(channel_id(2), adapt(TestService::at(2, milliseconds(2))))?;
    router.register(channel_id(3), adapt(TestService::at(3, milliseconds(2))))?;
    router.register(channel_id(4), adapt(TestService::new(4)))?;
    let _open_requests = router.take_output();
    answer_open(&mut router, &mut peer, 2, &[8, 0])?;
    answer_open(&mut router, &mut peer, 3, &[8, 0])?;
    let _events = router.take_events();

    assert_eq!(router.next_deadline(), Some(milliseconds(2)));
    router.command(channel_id(2), SessionCommand::Service(7), milliseconds(1))?;
    assert_eq!(
        router.take_events(),
        [SessionEvent(ServiceEvent::Command(2, 7))]
    );
    assert!(matches!(
        router.command(channel_id(8), SessionCommand::Service(1), Duration::ZERO),
        Err(RouterError::UnknownChannel(channel)) if channel == channel_id(8)
    ));
    assert!(matches!(
        router.command(channel_id(4), SessionCommand::Service(1), Duration::ZERO),
        Err(RouterError::ChannelNotOpen(channel)) if channel == channel_id(4)
    ));

    router.advance(milliseconds(2))?;
    assert_eq!(
        router.take_events(),
        [
            SessionEvent(ServiceEvent::Advanced(2)),
            SessionEvent(ServiceEvent::Advanced(3)),
        ]
    );
    assert_eq!(router.next_deadline(), Some(milliseconds(4)));
    router.advance(milliseconds(4))?;
    assert_eq!(
        router.take_events(),
        [SessionEvent(ServiceEvent::Advanced(0))]
    );
    assert_eq!(router.next_deadline(), None);
    Ok(())
}

#[test]
fn service_outbox_selects_plaintext_or_encryption() -> TestResult {
    let control = TestService::new(0).with_output_on_open();
    let (mut router, mut peer) = router_with_control(control)?;
    let sent = sent_messages(&mut router, &mut peer)?;
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[0].flags, 0x0b);
    assert_eq!(sent[0].id, 100);
    assert_eq!(sent[0].body, [0]);
    assert_eq!(sent[1].flags, 0x03);
    assert_eq!(sent[1].id, 11);
    assert_eq!(sent[1].body, [0]);
    Ok(())
}

#[test]
fn service_failure_names_its_channel_and_preserves_prior_output() -> TestResult {
    let (mut router, mut peer) = router_with_control(TestService::new(0))?;
    let service = TestService::new(2)
        .failing(Operation::Receive)
        .with_output_on_receive();
    router.register(channel_id(2), adapt(service))?;
    let _open_request = sent_messages(&mut router, &mut peer)?;
    answer_open(&mut router, &mut peer, 2, &[8, 0])?;
    let _open_events = router.take_events();

    let message = encrypted_message(&mut peer, 2, 42, &[9])?;
    assert!(matches!(
        expect_failure(router.receive(&message, Duration::ZERO))?,
        RouterError::Service { channel, .. } if channel == channel_id(2)
    ));
    assert_eq!(
        router.take_events(),
        [SessionEvent(ServiceEvent::Received(2, 42, vec![9]))]
    );
    let sent = sent_messages(&mut router, &mut peer)?;
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].id, 77);
    assert_eq!(sent[0].flags, 0x0b);
    assert!(matches!(
        expect_failure(router.advance(Duration::ZERO))?,
        RouterError::RouterFailed
    ));
    Ok(())
}

#[test]
fn open_command_and_advance_failures_are_typed() -> TestResult {
    let (link, _peer) = authenticated_link()?;
    assert!(matches!(
        Router::new(
            link,
            adapt(TestService::new(0).failing(Operation::Open)),
            Duration::ZERO
        ),
        Err(RouterError::Service { channel, .. }) if channel == ChannelId::CONTROL
    ));

    let (mut router, mut peer) = router_with_control(TestService::new(0))?;
    router.register(
        channel_id(2),
        adapt(TestService::new(2).failing(Operation::Command)),
    )?;
    let _open_request = router.take_output();
    answer_open(&mut router, &mut peer, 2, &[8, 0])?;
    assert!(matches!(
        expect_failure(router.command(channel_id(2), SessionCommand::Service(1), Duration::ZERO))?,
        RouterError::Service { channel, .. } if channel == channel_id(2)
    ));

    let (mut router, mut peer) = router_with_control(TestService::new(0))?;
    router.register(
        channel_id(2),
        adapt(TestService::at(2, Duration::ZERO).failing(Operation::Advance)),
    )?;
    let _open_request = router.take_output();
    answer_open(&mut router, &mut peer, 2, &[8, 0])?;
    assert!(matches!(
        expect_failure(router.advance(Duration::ZERO))?,
        RouterError::Service { channel, .. } if channel == channel_id(2)
    ));
    Ok(())
}

#[test]
fn link_failure_becomes_a_terminal_router_error() -> TestResult {
    let (mut router, _peer) = router_with_control(TestService::new(0))?;
    let malformed_tls = [0, 0x0b, 0, 1, 0xff];
    assert!(matches!(
        expect_failure(router.receive(&malformed_tls, Duration::ZERO))?,
        RouterError::Link(LinkError::Security(_))
    ));
    assert!(matches!(
        expect_failure(router.receive(&[], Duration::ZERO))?,
        RouterError::RouterFailed
    ));
    Ok(())
}

#[test]
fn plaintext_open_answers_use_the_same_service_policy() -> TestResult {
    let (mut router, _peer) = router_with_control(TestService::new(0))?;
    router.register(channel_id(2), adapt(TestService::new(2)))?;
    let _open_request = router.take_output();
    let response = plaintext_control_message(2, 8, &[8, 0])?;
    assert!(matches!(
        expect_failure(router.receive(&response, Duration::ZERO))?,
        RouterError::PlaintextMessageRejected { channel, id: 8 } if channel == channel_id(2)
    ));
    Ok(())
}
