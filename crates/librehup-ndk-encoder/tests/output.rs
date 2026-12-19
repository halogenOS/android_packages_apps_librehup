// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use librehup_aap_media::VideoCommand;
use librehup_ndk_encoder::{BufferFlags, EncodedBuffer, OutputError};

fn buffer(flags: BufferFlags, presentation_time_us: i64, bytes: &[u8]) -> EncodedBuffer {
    EncodedBuffer {
        flags,
        presentation_time_us,
        bytes: bytes.to_vec(),
    }
}

#[test]
fn codec_configuration_ignores_presentation_time() {
    let output = buffer(BufferFlags::new(true, false), -1, &[0, 0, 0, 1]).into_output();

    assert_eq!(
        output,
        Ok(Some(VideoCommand::CodecConfiguration {
            bytes: vec![0, 0, 0, 1],
        }))
    );
}

#[test]
fn frame_preserves_bytes_and_microsecond_timestamp() {
    let output = buffer(BufferFlags::default(), 1_250_123, &[1, 2, 3]).into_output();

    assert_eq!(
        output,
        Ok(Some(VideoCommand::Frame {
            timestamp: Duration::from_micros(1_250_123),
            bytes: vec![1, 2, 3],
        }))
    );
}

#[test]
fn largest_ndk_timestamp_is_representable() {
    let output = buffer(BufferFlags::default(), i64::MAX, &[1]).into_output();

    assert_eq!(
        output,
        Ok(Some(VideoCommand::Frame {
            timestamp: Duration::from_micros(i64::MAX.unsigned_abs()),
            bytes: vec![1],
        }))
    );
}

#[test]
fn empty_frame_produces_no_packet() {
    let output = buffer(BufferFlags::default(), 50, &[]).into_output();

    assert_eq!(output, Ok(None));
}

#[test]
fn empty_codec_configuration_is_rejected() {
    let output = buffer(BufferFlags::new(true, false), 0, &[]).into_output();

    assert_eq!(output, Err(OutputError::EmptyCodecConfiguration));
}

#[test]
fn negative_frame_timestamp_is_rejected_even_without_bytes() {
    let output = buffer(BufferFlags::default(), -1, &[]).into_output();

    assert_eq!(output, Err(OutputError::NegativePresentationTime(-1)));
}

#[test]
fn end_of_stream_is_rejected_instead_of_becoming_a_frame() {
    let output = buffer(BufferFlags::new(false, true), 50, &[1]).into_output();

    assert_eq!(output, Err(OutputError::UnexpectedEndOfStream));
}
