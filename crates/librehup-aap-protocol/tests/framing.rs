// SPDX-License-Identifier: GPL-3.0-only
use librehup_aap_protocol::{
    Assembler, Decoder, Error, FragmentKind, Frame, Message, PLAINTEXT_FRAGMENT_SIZE,
};

type TestResult = Result<(), Error>;

fn drain(decoder: &mut Decoder) -> Result<Vec<Frame>, Error> {
    let mut frames = Vec::new();
    while let Some(frame) = decoder.next_frame()? {
        frames.push(frame);
    }
    Ok(frames)
}

fn decode_chunks(bytes: &[u8], chunk_size: usize) -> Result<Vec<Frame>, Error> {
    let mut decoder = Decoder::default();
    let mut frames = Vec::new();
    for chunk in bytes.chunks(chunk_size) {
        decoder.push(chunk);
        frames.extend(drain(&mut decoder)?);
    }
    Ok(frames)
}

fn decode_all(bytes: &[u8]) -> Result<Vec<Frame>, Error> {
    let mut decoder = Decoder::default();
    decoder.push(bytes);
    drain(&mut decoder)
}

fn expect_message(message: Option<Message>) -> Message {
    match message {
        Some(message) => message,
        None => panic!("expected a completed message"),
    }
}

#[test]
fn exact_wire_fixtures_preserve_headers_and_payloads() -> TestResult {
    let fixtures = vec![
        (
            vec![27, 0x0f, 0, 6, 0x80, 8, 1, 2, 3, 4],
            Frame::new(
                27,
                FragmentKind::Complete,
                true,
                true,
                None,
                vec![0x80, 8, 1, 2, 3, 4],
            )?,
        ),
        (
            vec![9, 0x05, 0, 3, 0, 0, 0, 7, 0x80, 4, 8],
            Frame::new(
                9,
                FragmentKind::First,
                true,
                false,
                Some(7),
                vec![0x80, 4, 8],
            )?,
        ),
        (
            vec![9, 0x04, 0, 2, 1, 2],
            Frame::new(9, FragmentKind::Continuation, true, false, None, vec![1, 2])?,
        ),
        (
            vec![9, 0x06, 0, 2, 3, 4],
            Frame::new(9, FragmentKind::Last, true, false, None, vec![3, 4])?,
        ),
    ];
    for (wire, frame) in fixtures {
        assert_eq!(decode_all(&wire)?, vec![frame.clone()]);
        let mut encoded = Vec::new();
        frame.encode(&mut encoded);
        assert_eq!(encoded, wire);
    }
    Ok(())
}

#[test]
fn every_split_point_and_chunk_size_preserves_coalesced_frames() -> TestResult {
    let expected = vec![
        Frame::new(
            3,
            FragmentKind::Complete,
            false,
            false,
            None,
            vec![0, 1, 2, 3],
        )?,
        Frame::new(
            9,
            FragmentKind::First,
            true,
            false,
            Some(7),
            vec![0x80, 4, 8],
        )?,
        Frame::new(9, FragmentKind::Continuation, true, false, None, vec![1, 2])?,
        Frame::new(9, FragmentKind::Last, true, false, None, vec![3, 4])?,
        Frame::new(27, FragmentKind::Complete, false, true, None, vec![0x80, 8])?,
    ];
    let wire = [
        &[3, 0x03, 0, 4, 0, 1, 2, 3][..],
        &[9, 0x05, 0, 3, 0, 0, 0, 7, 0x80, 4, 8][..],
        &[9, 0x04, 0, 2, 1, 2][..],
        &[9, 0x06, 0, 2, 3, 4][..],
        &[27, 0x0b, 0, 2, 0x80, 8][..],
    ]
    .concat();
    assert_eq!(decode_all(&wire)?, expected);

    for split in 0..=wire.len() {
        let mut decoder = Decoder::default();
        decoder.push(&wire[..split]);
        let mut actual = drain(&mut decoder)?;
        decoder.push(&wire[split..]);
        actual.extend(drain(&mut decoder)?);
        assert_eq!(actual, expected, "split at byte {split}");
    }
    for chunk_size in 1..=wire.len() {
        assert_eq!(decode_chunks(&wire, chunk_size)?, expected);
    }
    Ok(())
}

#[test]
fn valid_frames_precede_a_damaged_header_error() -> TestResult {
    let mut decoder = Decoder::default();
    decoder.push(&[1, 3, 0, 2, 0, 1, 2, 0xf3, 0, 0]);
    let first = decoder.next_frame()?;
    assert_eq!(
        first.map(|frame| frame.payload().to_vec()),
        Some(vec![0, 1])
    );
    assert_eq!(decoder.next_frame(), Err(Error::UnknownFlagBits(0xf3)));
    Ok(())
}

#[test]
fn interleaved_channels_assemble_independently() -> TestResult {
    let mut assembler = Assembler::default();
    assert!(
        assembler
            .push(Frame::new(
                9,
                FragmentKind::First,
                true,
                false,
                Some(6),
                vec![0x80, 4, 8],
            )?)?
            .is_none()
    );
    assert!(
        assembler
            .push(Frame::new(
                27,
                FragmentKind::First,
                false,
                true,
                Some(5),
                vec![0x80, 8],
            )?)?
            .is_none()
    );

    let audio = expect_message(assembler.push(Frame::new(
        9,
        FragmentKind::Last,
        true,
        false,
        None,
        vec![1, 2, 3],
    )?)?);
    assert_eq!(
        audio,
        Message::new(9, 0x8004, true, false, vec![8, 1, 2, 3])
    );

    assert!(
        assembler
            .push(Frame::new(
                27,
                FragmentKind::Continuation,
                false,
                true,
                None,
                vec![7],
            )?)?
            .is_none()
    );
    let video = expect_message(assembler.push(Frame::new(
        27,
        FragmentKind::Last,
        false,
        true,
        None,
        vec![9, 9],
    )?)?);
    assert_eq!(video, Message::new(27, 0x8008, false, true, vec![7, 9, 9]));
    Ok(())
}

#[test]
fn duplicate_starts_and_complete_interruptions_are_rejected() -> TestResult {
    let first = Frame::new(7, FragmentKind::First, false, false, Some(4), vec![0, 1])?;
    let mut assembler = Assembler::default();
    assert!(assembler.push(first.clone())?.is_none());
    assert_eq!(
        assembler.push(first),
        Err(Error::DuplicateFirstFragment { channel: 7 })
    );
    assert_eq!(
        assembler.push(Frame::new(
            7,
            FragmentKind::Complete,
            false,
            false,
            None,
            vec![0, 1],
        )?),
        Err(Error::CompleteMessageInterruptsFragments { channel: 7 })
    );
    Ok(())
}

#[test]
fn continuations_require_a_start() -> TestResult {
    for kind in [FragmentKind::Continuation, FragmentKind::Last] {
        let mut assembler = Assembler::default();
        let frame = Frame::new(4, kind, false, false, None, vec![0])?;
        assert_eq!(
            assembler.push(frame),
            Err(Error::ContinuationWithoutFirst { channel: 4, kind })
        );
    }
    Ok(())
}

#[test]
fn control_and_encryption_cannot_change_within_a_message() -> TestResult {
    for (control, encrypted) in [(false, true), (true, false), (true, true)] {
        let mut assembler = Assembler::default();
        assert!(
            assembler
                .push(Frame::new(
                    3,
                    FragmentKind::First,
                    false,
                    false,
                    Some(4),
                    vec![0, 1],
                )?)?
                .is_none()
        );
        assert_eq!(
            assembler.push(Frame::new(
                3,
                FragmentKind::Last,
                control,
                encrypted,
                None,
                vec![2, 3],
            )?),
            Err(Error::FragmentFlagsChanged { channel: 3 })
        );
    }
    Ok(())
}

#[test]
fn complete_and_fragmented_messages_require_message_ids() -> TestResult {
    let mut assembler = Assembler::default();
    assert_eq!(
        assembler.push(Frame::new(
            2,
            FragmentKind::Complete,
            false,
            false,
            None,
            vec![0],
        )?),
        Err(Error::MissingMessageId { channel: 2 })
    );

    let mut assembler = Assembler::default();
    assert!(
        assembler
            .push(Frame::new(
                2,
                FragmentKind::First,
                false,
                false,
                Some(1),
                vec![]
            )?)?
            .is_none()
    );
    assert_eq!(
        assembler.push(Frame::new(
            2,
            FragmentKind::Last,
            false,
            false,
            None,
            vec![0]
        )?),
        Err(Error::MissingMessageId { channel: 2 })
    );
    Ok(())
}

#[test]
fn inconsistent_fragment_lengths_are_rejected() -> TestResult {
    assert_eq!(
        Frame::new(5, FragmentKind::First, false, false, Some(2), vec![0, 1]),
        Err(Error::InvalidFirstFragmentLength {
            declared: 2,
            actual: 2,
        })
    );

    let mut assembler = Assembler::default();
    assert!(
        assembler
            .push(Frame::new(
                5,
                FragmentKind::First,
                false,
                false,
                Some(4),
                vec![0, 1]
            )?)?
            .is_none()
    );
    assert_eq!(
        assembler.push(Frame::new(
            5,
            FragmentKind::Continuation,
            false,
            false,
            None,
            vec![2, 3, 4],
        )?),
        Err(Error::FragmentExceedsTotalLength {
            channel: 5,
            declared: 4,
            actual: 5,
        })
    );

    let mut assembler = Assembler::default();
    assert!(
        assembler
            .push(Frame::new(
                5,
                FragmentKind::First,
                false,
                false,
                Some(4),
                vec![0, 1]
            )?)?
            .is_none()
    );
    assert_eq!(
        assembler.push(Frame::new(
            5,
            FragmentKind::Last,
            false,
            false,
            None,
            vec![2]
        )?),
        Err(Error::LastFragmentLengthMismatch {
            channel: 5,
            declared: 4,
            actual: 3,
        })
    );
    Ok(())
}

#[test]
fn outbound_frame_validation_rejects_malformed_wire_shapes() {
    assert_eq!(
        Frame::new(1, FragmentKind::Complete, false, false, Some(0), vec![]),
        Err(Error::UnexpectedTotalLength(FragmentKind::Complete))
    );
    assert_eq!(
        Frame::new(1, FragmentKind::First, false, false, None, vec![]),
        Err(Error::MissingTotalLength(FragmentKind::First))
    );
    for kind in [FragmentKind::Continuation, FragmentKind::Last] {
        assert_eq!(
            Frame::new(1, kind, false, false, Some(1), vec![]),
            Err(Error::UnexpectedTotalLength(kind))
        );
    }
    assert_eq!(
        Frame::new(
            1,
            FragmentKind::Complete,
            false,
            false,
            None,
            vec![0; 65_536]
        ),
        Err(Error::PayloadTooLong { length: 65_536 })
    );
}

#[test]
fn complete_outbound_message_round_trips() -> TestResult {
    let original = Message::new(9, 0x8004, false, false, vec![8, 1, 0]);
    let wire = original.encode()?;
    assert_eq!(wire, [9, 3, 0, 5, 0x80, 4, 8, 1, 0]);
    let frames = decode_all(&wire)?;
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].kind(), FragmentKind::Complete);
    assert_eq!(frames[0].total(), None);
    assert_eq!(frames[0].payload(), [0x80, 4, 8, 1, 0]);
    let decoded = expect_message(Assembler::default().push(frames[0].clone())?);
    assert_eq!(decoded, original);
    Ok(())
}

#[test]
fn outbound_boundaries_fragment_and_round_trip() -> TestResult {
    for payload_size in [
        PLAINTEXT_FRAGMENT_SIZE - 1,
        PLAINTEXT_FRAGMENT_SIZE,
        PLAINTEXT_FRAGMENT_SIZE + 1,
        PLAINTEXT_FRAGMENT_SIZE * 2 - 1,
        PLAINTEXT_FRAGMENT_SIZE * 2,
        PLAINTEXT_FRAGMENT_SIZE * 2 + 1,
    ] {
        let body = (0..payload_size - 2)
            .map(|index| index.to_le_bytes()[0])
            .collect();
        let original = Message::new(27, 0x8008, true, false, body);
        let frames = decode_all(&original.encode()?)?;
        let expected_count = payload_size.div_ceil(PLAINTEXT_FRAGMENT_SIZE);
        assert_eq!(frames.len(), expected_count, "payload size {payload_size}");
        let total = u32::try_from(payload_size).map_err(|_| Error::MessageTooLong {
            length: payload_size,
        })?;
        let mut assembler = Assembler::default();
        for (index, frame) in frames.iter().enumerate() {
            let expected_kind = match (expected_count, index) {
                (1, 0) => FragmentKind::Complete,
                (_, 0) => FragmentKind::First,
                (count, index) if index + 1 == count => FragmentKind::Last,
                _ => FragmentKind::Continuation,
            };
            assert_eq!(frame.kind(), expected_kind);
            assert!(frame.is_control());
            assert!(!frame.is_encrypted());
            assert!(frame.payload().len() <= PLAINTEXT_FRAGMENT_SIZE);
            if index + 1 < expected_count {
                assert_eq!(frame.payload().len(), PLAINTEXT_FRAGMENT_SIZE);
            }
            match expected_kind {
                FragmentKind::Complete => assert_eq!(frame.total(), None),
                FragmentKind::First => assert_eq!(frame.total(), Some(total)),
                FragmentKind::Continuation | FragmentKind::Last => {
                    assert_eq!(frame.total(), None);
                }
            }
            let result = assembler.push(frame.clone())?;
            if index + 1 == expected_count {
                assert_eq!(expect_message(result), original);
            } else {
                assert!(result.is_none());
            }
        }
    }
    Ok(())
}

#[test]
fn the_longest_single_fragment_body_is_sent_whole_and_one_byte_more_is_split() -> TestResult {
    let kinds = |length| -> Result<Vec<FragmentKind>, Error> {
        let message = Message::new(27, 0x8003, false, false, vec![0; length]);
        Ok(decode_all(&message.encode()?)?
            .iter()
            .map(Frame::kind)
            .collect())
    };

    assert_eq!(
        kinds(Message::MAX_SINGLE_FRAGMENT_BODY)?,
        [FragmentKind::Complete]
    );
    assert_eq!(
        kinds(Message::MAX_SINGLE_FRAGMENT_BODY + 1)?,
        [FragmentKind::First, FragmentKind::Last]
    );
    Ok(())
}
