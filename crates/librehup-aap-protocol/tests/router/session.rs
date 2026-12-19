// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use librehup_aap_protocol::RouterError;

use super::super::support::{TestResult, decode_wire, encrypted_message, expect_failure};
use super::service::{
    ServiceEvent, SessionCommand, SessionEvent, TestService, adapt, answer_open, channel_id,
    milliseconds, router_with_control,
};

#[test]
fn service_traffic_before_discovery_is_terminal() -> TestResult {
    let (mut router, mut peer) = router_with_control(TestService::before_discovery())?;
    let message = encrypted_message(&mut peer, 2, 42, &[1])?;
    assert!(matches!(
        expect_failure(router.receive(&message, Duration::ZERO))?,
        RouterError::ServiceBeforeDiscovery(channel) if channel == channel_id(2)
    ));
    Ok(())
}

#[test]
fn discovery_applies_before_the_next_message_in_the_same_chunk() -> TestResult {
    let control = TestService::before_discovery().discovering_on_receive();
    let (mut router, mut peer) = router_with_control(control)?;
    router.register(channel_id(2), adapt(TestService::new(2)))?;
    let _events = router.take_events();
    let _open_request = router.take_output();

    let discovery = encrypted_message(&mut peer, 0, 6, &[])?;
    let pending = encrypted_message(&mut peer, 2, 42, &[7])?;
    router.receive(&[discovery, pending].concat(), Duration::ZERO)?;
    assert_eq!(
        router.take_events(),
        [
            SessionEvent(ServiceEvent::Received(0, 6, vec![])),
            SessionEvent(ServiceEvent::Received(2, 42, vec![7])),
        ]
    );
    Ok(())
}

#[test]
fn local_shutdown_ignores_noncontrol_messages_commands_and_deadlines() -> TestResult {
    let control = TestService::at(0, milliseconds(5)).stopping_on_command();
    let (mut router, mut peer) = router_with_control(control)?;
    router.register(channel_id(2), adapt(TestService::at(2, milliseconds(1))))?;
    let _open_request = router.take_output();
    answer_open(&mut router, &mut peer, 2, &[8, 0])?;
    let _events = router.take_events();

    router.command(
        librehup_aap_protocol::ChannelId::CONTROL,
        SessionCommand::Service(1),
        Duration::ZERO,
    )?;
    assert_eq!(router.next_deadline(), Some(milliseconds(5)));
    let message = encrypted_message(&mut peer, 2, 42, &[1])?;
    router.receive(&message, milliseconds(2))?;
    router.command(channel_id(2), SessionCommand::Service(7), milliseconds(2))?;
    router.advance(milliseconds(5))?;
    assert_eq!(
        router.take_events(),
        [
            SessionEvent(ServiceEvent::Command(0, 1)),
            SessionEvent(ServiceEvent::Advanced(0)),
        ]
    );
    Ok(())
}

#[test]
fn vehicle_shutdown_flushes_its_response_and_skips_the_rest_of_the_chunk() -> TestResult {
    let control = TestService::new(0)
        .ending_on_receive()
        .with_output_on_receive();
    let (mut router, mut peer) = router_with_control(control)?;
    router.register(channel_id(2), adapt(TestService::new(2)))?;
    let _open_request = router.take_output();
    answer_open(&mut router, &mut peer, 2, &[8, 0])?;
    let _events = router.take_events();

    let shutdown = encrypted_message(&mut peer, 0, 15, &[])?;
    let service = encrypted_message(&mut peer, 2, 42, &[1])?;
    let malformed_tls = [9, 0x0b, 0, 1, 0xff];
    router.receive(
        &[shutdown, service, malformed_tls.to_vec()].concat(),
        Duration::ZERO,
    )?;
    assert_eq!(
        router.take_events(),
        [SessionEvent(ServiceEvent::Received(0, 15, vec![]))]
    );
    let frames = decode_wire(&router.take_output());
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].flags, 0x0b);
    assert_eq!(router.next_deadline(), None);
    Ok(())
}
