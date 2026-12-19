// SPDX-License-Identifier: GPL-3.0-only
use librehup_audio_format::{
    Gain, PcmFormat, SampleEncoding, VehicleChannels, VehicleEncoding, VehicleFormat,
};

use super::{Converter, VehicleFormatConverter};
use crate::encode::Quantize;
use crate::test_signals::{
    bytes_of, fit, frames_at, index, layout, sine, stereo, stream, vehicle, without_filter_fades,
};

const STEP_24_BIT: f64 = 1.0 / 8_388_608.0;

const STEP_16_BIT: f64 = 1.0 / 32_768.0;

fn converter(from: PcmFormat, to: VehicleFormat) -> VehicleFormatConverter {
    VehicleFormatConverter::new(from, to)
        .unwrap_or_else(|_| panic!("the converter from {from:?} to {to:?} fits the machine"))
}

fn converted(converter: &mut VehicleFormatConverter, from: PcmFormat, input: &[u8]) -> Vec<f64> {
    converted_at(converter, from, input, Gain::UNITY)
}

fn converted_at(
    converter: &mut VehicleFormatConverter,
    from: PcmFormat,
    input: &[u8],
    gain: Gain,
) -> Vec<f64> {
    let packet = index(from.packet_bytes());
    let mut output = Vec::new();
    for part in input.chunks(packet) {
        converter.convert(part, gain, &mut output);
    }
    converter.finish(&mut output);
    output
}

fn channel(samples: &[f64], index: usize, channels: usize) -> Vec<f64> {
    samples
        .iter()
        .skip(index)
        .step_by(channels)
        .copied()
        .collect()
}

fn inside(samples: &[f64], rate: u32) -> &[f64] {
    without_filter_fades(samples, rate, 1)
}

fn interleaved(left: &[f64], right: &[f64]) -> Vec<f64> {
    left.iter().zip(right).flat_map(|(l, r)| [*l, *r]).collect()
}

#[test]
fn makes_the_frames_that_the_stream_comes_to_in_every_format_of_the_contract() {
    let frames = 3 * 480 + 5;
    for encoding in SampleEncoding::ALL {
        for count in 1..=8 {
            for vehicle_channels in [VehicleChannels::Stereo, VehicleChannels::Mono] {
                let from = stream(24_000, encoding, layout(count));
                let to = vehicle(48_000, VehicleEncoding::Pcm16, vehicle_channels);
                let input = vec![0; frames * index(from.frame_bytes())];
                let output = converted(&mut converter(from, to), from, &input);
                let channels = index(to.pcm().channels().count());
                assert_eq!(output.len(), frames_at(24_000, 48_000, frames) * channels);
            }
        }
    }
}

#[test]
fn makes_the_frames_that_the_stream_comes_to_at_every_rate_of_the_contract() {
    let frames = 1_501;
    for rate in [
        8_000, 11_025, 22_050, 44_100, 48_000, 88_200, 96_000, 192_000,
    ] {
        let from = stream(rate, SampleEncoding::Float, stereo());
        let to = vehicle(
            48_000,
            VehicleEncoding::Pcm24Packed,
            VehicleChannels::Stereo,
        );
        let input = vec![0; frames * index(from.frame_bytes())];
        let output = converted(&mut converter(from, to), from, &input);
        assert_eq!(output.len(), frames_at(rate, 48_000, frames) * 2, "{rate}");
    }
}

#[test]
fn makes_nothing_of_no_input() {
    let from = stream(44_100, SampleEncoding::Pcm16, stereo());
    let to = vehicle(48_000, VehicleEncoding::Pcm16, VehicleChannels::Stereo);
    assert_eq!(
        converted(&mut converter(from, to), from, &[]),
        Vec::<f64>::new()
    );
}

#[test]
fn keeps_the_tone_of_each_channel_through_the_rate_in_one_step() {
    let (from, to) = (
        stream(96_000, SampleEncoding::Float, stereo()),
        vehicle(
            88_200,
            VehicleEncoding::Pcm24Packed,
            VehicleChannels::Stereo,
        ),
    );
    let left = sine(96_000, 1_000.0, 0.5, 19_200);
    let right = sine(96_000, 2_000.0, 0.25, 19_200);
    let output = converted(
        &mut converter(from, to),
        from,
        &bytes_of(SampleEncoding::Float, &interleaved(&left, &right)),
    );
    let left = fit(inside(&channel(&output, 0, 2), 88_200), 88_200, 1_000.0);
    let right = fit(inside(&channel(&output, 1, 2), 88_200), 88_200, 2_000.0);
    assert!((left.amplitude - 0.5).abs() < STEP_24_BIT);
    assert!((right.amplitude - 0.25).abs() < STEP_24_BIT);
    assert!(left.remainder < STEP_24_BIT && right.remainder < STEP_24_BIT);
}

#[test]
fn keeps_every_sample_when_only_the_encoding_of_the_vehicle_differs() {
    let (from, to) = (
        stream(48_000, SampleEncoding::Pcm16, stereo()),
        vehicle(
            48_000,
            VehicleEncoding::Pcm24Packed,
            VehicleChannels::Stereo,
        ),
    );
    let input: Vec<u8> = (0..=u8::MAX).collect();
    let output = converted(&mut converter(from, to), from, &input);
    let expected: Vec<f64> = input
        .as_chunks::<2>()
        .0
        .iter()
        .map(|sample| f64::from(i16::from_le_bytes(*sample)) / 32_768.0)
        .collect();
    assert_eq!(output, expected);
}

#[test]
fn keeps_a_full_scale_tone_within_full_scale_once_it_sounds() {
    let (from, to) = (
        stream(44_100, SampleEncoding::Float, layout(1)),
        vehicle(48_000, VehicleEncoding::Pcm16, VehicleChannels::Mono),
    );
    let input = bytes_of(SampleEncoding::Float, &sine(44_100, 1_000.0, 1.0, 44_100));
    let output = converted(&mut converter(from, to), from, &input);
    let peak = |samples: &[f64]| {
        samples
            .iter()
            .fold(0.0_f64, |peak, sample| peak.max(sample.abs()))
    };
    assert!(peak(inside(&output, 48_000)) <= 1.0 + STEP_24_BIT);
    assert!(peak(&output) < 1.0001, "{}", peak(&output));
}

#[test]
fn plays_one_channel_on_both_sides() {
    let (from, to) = (
        stream(24_000, SampleEncoding::Pcm16, layout(1)),
        vehicle(44_100, VehicleEncoding::Pcm16, VehicleChannels::Stereo),
    );
    let input = bytes_of(SampleEncoding::Pcm16, &sine(24_000, 440.0, 0.5, 4_800));
    let output = converted(&mut converter(from, to), from, &input);
    for index in 0..2 {
        let side = fit(inside(&channel(&output, index, 2), 44_100), 44_100, 440.0);
        assert!((side.amplitude - 0.5).abs() < STEP_16_BIT);
        assert!(side.remainder < STEP_16_BIT);
    }
}

fn gain(left: f32, right: f32) -> Gain {
    Gain::new(left, right).unwrap_or_else(|_| panic!("{left} and {right} are gains"))
}

fn kept_at(
    channels: usize,
    vehicle_channels: VehicleChannels,
    input: &[f64],
    gain: Gain,
) -> Vec<f64> {
    let (from, to) = (
        stream(48_000, SampleEncoding::Pcm16, layout(channels)),
        vehicle(48_000, VehicleEncoding::Pcm24Packed, vehicle_channels),
    );
    let input = bytes_of(SampleEncoding::Pcm16, input);
    converted_at(&mut converter(from, to), from, &input, gain)
}

#[test]
fn gives_a_single_channel_the_mean_of_both_sides_before_it_plays_on_both() {
    let output = kept_at(1, VehicleChannels::Stereo, &[0.5, 0.5], gain(1.0, 0.0));
    assert_eq!(output, [0.25; 4]);
}

#[test]
fn applies_the_gain_of_each_side_to_its_channel_before_the_mix() {
    let output = kept_at(2, VehicleChannels::Mono, &[0.5, 0.5], gain(1.0, 0.0));
    assert_eq!(output, [0.25]);
}

#[test]
fn starts_afresh_after_the_stream_ends() {
    let (from, to) = (
        stream(44_100, SampleEncoding::Pcm16, stereo()),
        vehicle(48_000, VehicleEncoding::Pcm16, VehicleChannels::Stereo),
    );
    let tone = sine(44_100, 440.0, 0.5, 4_410);
    let input = bytes_of(SampleEncoding::Pcm16, &interleaved(&tone, &tone));
    let mut converter = converter(from, to);
    let first = converted(&mut converter, from, &input);
    let second = converted(&mut converter, from, &input);
    assert_eq!(second, first);
}

#[test]
fn buffers_stop_growing_once_running() {
    let (from, to) = (
        stream(44_100, SampleEncoding::Float, layout(6)),
        vehicle(48_000, VehicleEncoding::Pcm16, VehicleChannels::Stereo),
    );
    let packet = vec![0; index(from.packet_bytes())];
    let mut converter = converter(from, to);
    let mut output = Vec::new();
    let capacities = |converter: &VehicleFormatConverter| {
        [converter.decoded.capacity(), converter.mixed.capacity()]
    };
    for _ in 0..4 {
        output.clear();
        converter.convert(&packet, Gain::UNITY, &mut output);
    }
    let running = capacities(&converter);
    for _ in 0..50 {
        output.clear();
        converter.convert(&packet, Gain::UNITY, &mut output);
    }
    assert_eq!(capacities(&converter), running);
}

fn quantize_of(from: PcmFormat, to: VehicleFormat) -> Quantize {
    converter(from, to).quantize()
}

#[test]
fn converts_exactly_when_neither_rate_nor_steps_nor_channel_levels_change() {
    for (from, to) in [
        (
            stream(48_000, SampleEncoding::Pcm16, stereo()),
            vehicle(
                48_000,
                VehicleEncoding::Pcm24Packed,
                VehicleChannels::Stereo,
            ),
        ),
        (
            stream(48_000, SampleEncoding::Pcm16, layout(1)),
            vehicle(48_000, VehicleEncoding::Pcm16, VehicleChannels::Stereo),
        ),
        (
            stream(44_100, SampleEncoding::Pcm24Packed, layout(1)),
            vehicle(44_100, VehicleEncoding::Pcm24Packed, VehicleChannels::Mono),
        ),
    ] {
        assert_eq!(quantize_of(from, to), Quantize::Exact, "{from:?} to {to:?}");
    }
}

#[test]
fn dithers_whenever_the_conversion_resamples_narrows_or_weighs_channels() {
    let stereo_vehicle = |rate, encoding| vehicle(rate, encoding, VehicleChannels::Stereo);
    for (from, to) in [
        (
            stream(44_100, SampleEncoding::Pcm16, stereo()),
            stereo_vehicle(48_000, VehicleEncoding::Pcm24Packed),
        ),
        (
            stream(48_000, SampleEncoding::Pcm24Packed, stereo()),
            stereo_vehicle(48_000, VehicleEncoding::Pcm16),
        ),
        (
            stream(48_000, SampleEncoding::Pcm32, stereo()),
            stereo_vehicle(48_000, VehicleEncoding::Pcm24Packed),
        ),
        (
            stream(48_000, SampleEncoding::Float, stereo()),
            stereo_vehicle(48_000, VehicleEncoding::Pcm24Packed),
        ),
        (
            stream(48_000, SampleEncoding::Pcm8_24, stereo()),
            stereo_vehicle(48_000, VehicleEncoding::Pcm24Packed),
        ),
        (
            stream(48_000, SampleEncoding::Pcm16, stereo()),
            vehicle(48_000, VehicleEncoding::Pcm16, VehicleChannels::Mono),
        ),
        (
            stream(48_000, SampleEncoding::Pcm16, layout(6)),
            stereo_vehicle(48_000, VehicleEncoding::Pcm16),
        ),
    ] {
        assert_eq!(
            quantize_of(from, to),
            Quantize::Dither,
            "{from:?} to {to:?}"
        );
    }
}
