// SPDX-License-Identifier: GPL-3.0-only
use librehup_audio_format::{Gain, PcmFormat, SampleEncoding, VehicleChannels, VehicleEncoding};

use super::{Encoder, Quantize, encode_float};
use crate::decode::decode_scaled;

fn encoded(encoding: VehicleEncoding, quantize: Quantize, samples: &[f64]) -> Vec<u8> {
    let mut bytes = Vec::new();
    Encoder::new(encoding).encode(samples, quantize, &mut bytes);
    bytes
}

fn on_steps() -> Vec<f64> {
    (-300..300).map(|step| f64::from(step) / 32_768.0).collect()
}

fn moved_from_steps(steps: &[i32]) -> usize {
    assert!(
        (-300..300)
            .zip(steps)
            .all(|(step, written)| (step - 1..=step + 1).contains(written))
    );
    (-300..300)
        .zip(steps)
        .filter(|(step, written)| step != *written)
        .count()
}

fn steps_16(bytes: &[u8]) -> Vec<i32> {
    bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|step| i32::from(i16::from_le_bytes(*step)))
        .collect()
}

#[test]
fn writes_back_what_decoding_read() {
    let extremes: [&[u8]; 2] = [
        &[0x00, 0x80, 0x01, 0x80, 0xFF, 0x7F, 0x00, 0x00, 0x34, 0x12],
        &[
            0x00, 0x00, 0x80, 0x01, 0x00, 0x80, 0xFF, 0xFF, 0x7F, 0x56, 0x34, 0x12,
        ],
    ];
    for (encoding, wide, bytes) in [
        (VehicleEncoding::Pcm16, SampleEncoding::Pcm16, extremes[0]),
        (
            VehicleEncoding::Pcm24Packed,
            SampleEncoding::Pcm24Packed,
            extremes[1],
        ),
    ] {
        let format = PcmFormat::fixed::<48_000>(wide, VehicleChannels::Mono);
        let mut samples = Vec::new();
        decode_scaled(format, bytes, Gain::UNITY, &mut samples);
        assert_eq!(encoded(encoding, Quantize::Exact, &samples), bytes);
    }
}

#[test]
fn saturates_at_full_scale() {
    for quantize in [Quantize::Exact, Quantize::Dither] {
        let bytes = encoded(
            VehicleEncoding::Pcm16,
            quantize,
            &[1.0, 2.0, -1.0 - 1.0 / 16_384.0, -2.0, f64::INFINITY],
        );
        assert_eq!(steps_16(&bytes), [32_767, 32_767, -32_768, -32_768, 32_767]);
    }
}

#[test]
fn writes_exact_samples_as_their_steps_without_noise() {
    let steps = steps_16(&encoded(
        VehicleEncoding::Pcm16,
        Quantize::Exact,
        &on_steps(),
    ));
    assert_eq!(steps, (-300..300).collect::<Vec<_>>());
}

#[test]
fn rounds_exact_samples_between_steps_to_the_nearest_step() {
    let steps = steps_16(&encoded(
        VehicleEncoding::Pcm16,
        Quantize::Exact,
        &[100.4 / 32_768.0, -100.6 / 32_768.0],
    ));
    assert_eq!(steps, [100, -101]);
}

#[test]
fn dithers_samples_that_lie_on_steps_alike() {
    let steps = steps_16(&encoded(
        VehicleEncoding::Pcm16,
        Quantize::Dither,
        &on_steps(),
    ));
    let moved = moved_from_steps(&steps);
    assert!((100..200).contains(&moved), "{moved}");
}

#[test]
fn keeps_digital_silence_silent_when_exact() {
    assert_eq!(
        encoded(VehicleEncoding::Pcm24Packed, Quantize::Exact, &[0.0; 64]),
        [0; 192]
    );
}

#[test]
fn dithers_digital_silence_like_every_other_sample() {
    let steps = steps_16(&encoded(
        VehicleEncoding::Pcm16,
        Quantize::Dither,
        &[0.0; 600],
    ));
    assert!(steps.iter().all(|step| (-1..=1).contains(step)));
    let moved = steps.iter().filter(|step| **step != 0).count();
    assert!((100..200).contains(&moved), "{moved}");
}

#[test]
fn leaves_the_average_of_values_between_two_steps_with_noise() {
    let samples = vec![100.5 / 32_768.0; 20_000];
    let steps = steps_16(&encoded(VehicleEncoding::Pcm16, Quantize::Dither, &samples));
    assert!(steps.iter().all(|step| (100..=101).contains(step)));
    let average = f64::from(steps.iter().sum::<i32>()) / 20_000.0;
    assert!((average - 100.5).abs() < 0.05, "{average}");
}

#[test]
fn joins_two_paths_exactly_only_when_both_are_exact() {
    use Quantize::{Dither, Exact};
    assert_eq!(Exact.joined(Exact), Exact);
    for (first, second) in [(Exact, Dither), (Dither, Exact), (Dither, Dither)] {
        assert_eq!(first.joined(second), Dither);
    }
}

#[test]
fn writes_floats_that_decoding_reads_back_rounded_to_32_bits() {
    let format = PcmFormat::fixed::<48_000>(SampleEncoding::Float, VehicleChannels::Stereo);
    let samples = [0.5, -1.0, 1.0 / 3.0, 0.0];
    let mut bytes = Vec::new();
    encode_float(&samples, &mut bytes);
    let mut decoded = Vec::new();
    decode_scaled(format, &bytes, Gain::UNITY, &mut decoded);
    assert_eq!(decoded, [0.5, -1.0, f64::from(1.0_f32 / 3.0), 0.0]);
}
