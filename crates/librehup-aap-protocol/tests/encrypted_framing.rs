// SPDX-License-Identifier: GPL-3.0-only
use librehup_aap_protocol::{Assembler, Error, FragmentKind, Frame, Message};

type TestResult = Result<(), Error>;

fn expect_message(message: Option<Message>) -> Message {
    match message {
        Some(message) => message,
        None => panic!("expected a completed message"),
    }
}

#[test]
fn encrypted_fragment_totals_describe_plaintext_not_ciphertext() -> TestResult {
    let ciphertext = vec![0xa5; 29];
    let first = Frame::new(
        0,
        FragmentKind::First,
        false,
        true,
        Some(4),
        ciphertext.clone(),
    )?;
    let mut wire = vec![0, 0x09, 0, 29, 0, 0, 0, 4];
    wire.extend_from_slice(&ciphertext);
    let mut encoded = Vec::new();
    first.encode(&mut encoded);
    assert_eq!(encoded, wire);

    let mut assembler = Assembler::default();
    assert!(assembler.push(first)?.is_none());
    let message = expect_message(assembler.push(Frame::new(
        0,
        FragmentKind::Last,
        false,
        true,
        None,
        ciphertext.clone(),
    )?)?);
    let mut combined_ciphertext = ciphertext.clone();
    combined_ciphertext.extend_from_slice(&ciphertext);
    assert_eq!(message.body(), &combined_ciphertext[2..]);
    Ok(())
}

#[test]
fn outbound_plaintext_cannot_be_marked_encrypted() {
    assert_eq!(
        Message::new(0, 4, false, true, vec![8, 0]).encode(),
        Err(Error::PlaintextMessageMarkedEncrypted)
    );
}
