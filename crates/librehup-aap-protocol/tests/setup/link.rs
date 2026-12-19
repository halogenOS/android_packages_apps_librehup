// SPDX-License-Identifier: GPL-3.0-only
use std::io::Write;

use super::support::{
    TestResult, authenticated_link, complete_tls, decode_wire, decrypt_records, encrypted_message,
    expect_failure, into_link, negotiate, plaintext_message, setup_with_peer,
};
use librehup_aap_protocol::{
    Error, LinkError, Message, PLAINTEXT_FRAGMENT_SIZE, SecurityError, SetupEvent,
};
use rustls::ClientConnection;

fn encrypted_plaintext_fragments(
    peer: &mut ClientConnection,
    channel: u8,
    id: u16,
    body: &[u8],
    fragment_size: usize,
) -> TestResult<Vec<u8>> {
    let mut payload = Vec::new();
    payload.extend_from_slice(&id.to_be_bytes());
    payload.extend_from_slice(body);
    let total = u32::try_from(payload.len())?;
    let mut chunks = payload.chunks(fragment_size).peekable();
    let mut first = true;
    let mut wire = Vec::new();
    while let Some(chunk) = chunks.next() {
        peer.writer().write_all(chunk)?;
        let mut encrypted = Vec::new();
        while peer.wants_write() {
            let _bytes_written = peer.write_tls(&mut encrypted)?;
        }
        let length = u16::try_from(encrypted.len())?;
        let kind = if first {
            1
        } else if chunks.peek().is_none() {
            2
        } else {
            0
        };
        wire.extend_from_slice(&[channel, 0x08 | kind]);
        wire.extend_from_slice(&length.to_be_bytes());
        if first {
            wire.extend_from_slice(&total.to_be_bytes());
        }
        wire.extend_from_slice(&encrypted);
        first = false;
    }
    Ok(wire)
}

#[test]
fn unfinished_setup_is_returned_without_becoming_a_link() -> TestResult {
    let (setup, _peer) = setup_with_peer()?;
    let mut setup = expect_failure(setup.into_authenticated())?;
    negotiate(&mut setup, usize::MAX)?;
    Ok(())
}

#[test]
fn every_split_and_coalesced_authentication_preserve_encrypted_messages() -> TestResult {
    let control_body = [1, 2, 3];
    let service_body = [4, 5, 6, 7];
    let expected = vec![
        Message::new(0, 11, false, true, control_body.to_vec()),
        Message::new(9, 0x8004, false, true, service_body.to_vec()),
    ];

    let (mut setup, mut peer) = setup_with_peer()?;
    negotiate(&mut setup, usize::MAX)?;
    complete_tls(&mut setup, &mut peer, usize::MAX)?;
    let authentication = encrypted_message(&mut peer, 0, 4, &[8, 0])?;
    let control = encrypted_message(&mut peer, 0, 11, &control_body)?;
    let service = encrypted_message(&mut peer, 9, 0x8004, &service_body)?;
    let wire_length = authentication.len() + control.len() + service.len();

    for split in 0..=wire_length {
        let (mut setup, mut peer) = setup_with_peer()?;
        negotiate(&mut setup, usize::MAX)?;
        complete_tls(&mut setup, &mut peer, usize::MAX)?;
        let authentication = encrypted_message(&mut peer, 0, 4, &[8, 0])?;
        let control = encrypted_message(&mut peer, 0, 11, &control_body)?;
        let service = encrypted_message(&mut peer, 9, 0x8004, &service_body)?;
        let wire = [authentication, control, service].concat();

        let first_events = setup.receive(&wire[..split])?;
        let (mut link, remaining) = if first_events == [SetupEvent::ReadyForDiscovery] {
            (into_link(setup)?, &wire[split..])
        } else {
            assert_eq!(first_events, []);
            assert_eq!(
                setup.receive(&wire[split..])?,
                [SetupEvent::ReadyForDiscovery]
            );
            (into_link(setup)?, &[][..])
        };
        assert_eq!(link.receive(remaining)?, expected, "split at byte {split}");
    }
    Ok(())
}

#[test]
fn outbound_encryption_flag_selects_wire_encoding() -> TestResult {
    let (mut link, mut peer) = authenticated_link()?;
    for (channel, id, body, encrypted) in [
        (0, 11, &[1, 2, 3][..], false),
        (9, 0x8004, &[4, 5, 6][..], true),
    ] {
        link.send(&Message::new(channel, id, false, encrypted, body.to_vec()))?;
        let frames = decode_wire(&link.take_output());
        assert_eq!(frames.len(), 1);
        let frame = &frames[0];
        assert_eq!(frame.channel, channel);
        assert_eq!(frame.flags, if encrypted { 0x0b } else { 0x03 });
        assert_eq!(frame.total, None);
        let mut expected = id.to_be_bytes().to_vec();
        expected.extend_from_slice(body);
        let actual = if encrypted {
            decrypt_records(&mut peer, &frame.payload)?
        } else {
            frame.payload.clone()
        };
        assert_eq!(actual, expected);
    }
    Ok(())
}

#[test]
fn inbound_plaintext_fragments_reassemble_after_separate_encryption() -> TestResult {
    let (mut link, mut peer) = authenticated_link()?;
    let body = (0_u8..23)
        .map(|value| value.to_le_bytes()[0])
        .collect::<Vec<_>>();
    let wire = encrypted_plaintext_fragments(&mut peer, 27, 0x8008, &body, 7)?;
    assert_eq!(
        link.receive(&wire)?,
        [Message::new(27, 0x8008, false, true, body)]
    );
    Ok(())
}

#[test]
fn outbound_fragments_encrypt_separately_and_declare_plaintext_total() -> TestResult {
    let (mut link, mut peer) = authenticated_link()?;
    let body = (0..PLAINTEXT_FRAGMENT_SIZE * 2)
        .map(|index| index.to_le_bytes()[0])
        .collect::<Vec<_>>();
    let id = 0x8008;
    link.send(&Message::new(27, id, true, true, body.clone()))?;

    let frames = decode_wire(&link.take_output());
    assert_eq!(frames.len(), 3);
    assert_eq!(
        frames.iter().map(|frame| frame.flags).collect::<Vec<_>>(),
        [0x0d, 0x0c, 0x0e]
    );
    let expected_total = u32::try_from(body.len() + 2)?;
    assert_eq!(frames[0].total, Some(expected_total));
    assert_eq!(frames[1].total, None);
    assert_eq!(frames[2].total, None);

    let mut plaintext = Vec::new();
    for frame in &frames {
        let fragment = decrypt_records(&mut peer, &frame.payload)?;
        assert!(fragment.len() <= PLAINTEXT_FRAGMENT_SIZE);
        plaintext.extend_from_slice(&fragment);
    }
    let mut expected = id.to_be_bytes().to_vec();
    expected.extend_from_slice(&body);
    assert_eq!(plaintext, expected);
    Ok(())
}

#[test]
fn plaintext_control_messages_are_delivered_after_authentication() -> TestResult {
    let (mut link, _peer) = authenticated_link()?;
    let messages = link.receive(&plaintext_message(0, 11, &[1, 2])?)?;
    assert_eq!(messages, [Message::new(0, 11, false, false, vec![1, 2])]);
    Ok(())
}

#[test]
fn plaintext_first_fragment_waits_for_the_complete_message() -> TestResult {
    let (mut link, _peer) = authenticated_link()?;
    let first_fragment = [9, 0x01, 0, 4, 0, 0, 0, 8, 0x80, 0x04, 1, 2];
    let last_fragment = [9, 0x02, 0, 4, 3, 4, 5, 6];
    assert_eq!(link.receive(&first_fragment)?, []);
    assert_eq!(
        link.receive(&last_fragment)?,
        [Message::new(
            9,
            0x8004,
            false,
            false,
            vec![1, 2, 3, 4, 5, 6]
        )]
    );
    Ok(())
}

#[test]
fn plaintext_messages_do_not_disable_the_link() -> TestResult {
    let (mut link, mut peer) = authenticated_link()?;
    assert_eq!(
        link.receive(&plaintext_message(9, 0x8004, &[1, 2])?)?,
        [Message::new(9, 0x8004, false, false, vec![1, 2])]
    );
    assert_eq!(link.receive(&[])?, []);
    let encrypted = encrypted_message(&mut peer, 9, 0x8004, &[3, 4])?;
    assert_eq!(
        link.receive(&encrypted)?,
        [Message::new(9, 0x8004, false, true, vec![3, 4])]
    );
    Ok(())
}

#[test]
fn malformed_tls_records_are_terminal() -> TestResult {
    let (mut link, _peer) = authenticated_link()?;
    let mut wire = vec![0, 0x0b, 0, 16];
    wire.extend_from_slice(&[0xff; 16]);
    assert!(matches!(
        expect_failure(link.receive(&wire))?,
        LinkError::Security(SecurityError::TlsProcess(_))
    ));
    assert!(matches!(
        expect_failure(link.receive(&[]))?,
        LinkError::LinkFailed
    ));
    assert!(matches!(
        expect_failure(link.send(&Message::new(9, 0x8004, false, true, vec![1])))?,
        LinkError::LinkFailed
    ));
    Ok(())
}

#[test]
fn broken_encrypted_fragment_sequences_are_terminal() -> TestResult {
    let (mut link, mut peer) = authenticated_link()?;
    let mut wire = encrypted_message(&mut peer, 4, 0x8004, &[1, 2])?;
    wire[1] = 0x0a;
    assert!(matches!(
        expect_failure(link.receive(&wire))?,
        LinkError::Framing(Error::ContinuationWithoutFirst {
            channel: 4,
            kind: librehup_aap_protocol::FragmentKind::Last
        })
    ));
    assert!(matches!(
        expect_failure(link.receive(&[]))?,
        LinkError::LinkFailed
    ));
    Ok(())
}

#[test]
fn decrypted_bodies_do_not_appear_in_debug() -> TestResult {
    let (mut link, mut peer) = authenticated_link()?;
    let body = b"decrypted-sensitive-marker";
    let wire = encrypted_message(&mut peer, 9, 0x8004, body)?;
    let messages = link.receive(&wire)?;
    let debug = format!("{:?}", messages[0]);
    assert!(!debug.contains("decrypted-sensitive-marker"));
    assert!(!debug.contains(&format!("{:?}", messages[0].body())));
    Ok(())
}
