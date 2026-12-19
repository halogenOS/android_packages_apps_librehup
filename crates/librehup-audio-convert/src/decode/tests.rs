// SPDX-License-Identifier: GPL-3.0-only
use librehup_audio_format::{Gain, PcmFormat, SampleEncoding, VehicleChannels};

use super::{decode, decode_scaled};

fn decoded(encoding: SampleEncoding, bytes: &[u8]) -> Vec<f64> {
    let mut samples = Vec::new();
    decode(encoding, bytes, &mut samples);
    samples
}

#[test]
fn reads_integers_with_full_scale_at_minus_one() {
    assert_eq!(
        decoded(SampleEncoding::Pcm16, &[0x00, 0x80, 0x00, 0x00, 0xFF, 0x7F]),
        [-1.0, 0.0, 32_767.0 / 32_768.0]
    );
    assert_eq!(
        decoded(
            SampleEncoding::Pcm24Packed,
            &[0x00, 0x00, 0x80, 0x00, 0x00, 0x40, 0xFF, 0xFF, 0x7F]
        ),
        [-1.0, 0.5, 8_388_607.0 / 8_388_608.0]
    );
    assert_eq!(
        decoded(
            SampleEncoding::Pcm32,
            &[0x00, 0x00, 0x00, 0x80, 0x00, 0x00, 0x00, 0xC0]
        ),
        [-1.0, -0.5]
    );
}

#[test]
fn reads_8_24_samples_with_full_scale_at_bit_23_and_keeps_their_headroom() {
    let bytes: Vec<u8> = [-(1 << 23), 1 << 22, 3 << 23]
        .into_iter()
        .flat_map(i32::to_le_bytes)
        .collect();
    assert_eq!(decoded(SampleEncoding::Pcm8_24, &bytes), [-1.0, 0.5, 3.0]);
}

#[test]
fn reads_floats_as_they_are() {
    let bytes: Vec<u8> = [0.25_f32, -2.0, 0.0]
        .into_iter()
        .flat_map(f32::to_le_bytes)
        .collect();
    assert_eq!(decoded(SampleEncoding::Float, &bytes), [0.25, -2.0, 0.0]);
}

#[test]
fn turns_floats_that_are_not_finite_into_silence() {
    let bytes: Vec<u8> = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.5]
        .into_iter()
        .flat_map(f32::to_le_bytes)
        .collect();
    assert_eq!(decoded(SampleEncoding::Float, &bytes), [0.0, 0.0, 0.0, 0.5]);
}

#[test]
fn scales_each_sample_by_the_gain_of_its_channel() {
    let stereo = PcmFormat::fixed::<48_000>(SampleEncoding::Pcm16, VehicleChannels::Stereo);
    let frame = |left: i16, right: i16| [left.to_le_bytes(), right.to_le_bytes()].concat();
    let bytes = [frame(8_192, 8_192), frame(-4_096, -4_096)].concat();
    let gain = Gain::new(1.0, 0.25).unwrap_or_else(|_| panic!("1 and 0.25 are gains"));
    let mut samples = Vec::new();
    decode_scaled(stereo, &bytes, gain, &mut samples);
    assert_eq!(samples, [0.25, 0.0625, -0.125, -0.031_25]);
}

#[test]
fn reads_at_unity_gain_exactly_what_the_bytes_hold() {
    let mono = PcmFormat::fixed::<48_000>(SampleEncoding::Pcm16, VehicleChannels::Mono);
    let mut samples = vec![0.5];
    decode_scaled(mono, &[0xFF, 0x7F, 0x00, 0x80], Gain::UNITY, &mut samples);
    assert_eq!(samples, [0.5, 32_767.0 / 32_768.0, -1.0]);
}
