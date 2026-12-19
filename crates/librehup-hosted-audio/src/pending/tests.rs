// SPDX-License-Identifier: GPL-3.0-only
use librehup_audio_convert::{Quantize, decode_scaled};
use librehup_audio_mix::VehicleSamples;

use super::Pending;
use crate::test_support::pattern;
use crate::{Gain, VehicleChannels, VehicleEncoding, VehicleFormat};

fn vehicle() -> VehicleFormat {
    VehicleFormat::new(48_000, VehicleEncoding::Pcm16, VehicleChannels::Stereo)
        .unwrap_or_else(|_| panic!("the vehicle plays 48 kHz"))
}

fn floats_of(bytes: &[u8]) -> Vec<f64> {
    let mut samples = Vec::new();
    decode_scaled(vehicle().pcm(), bytes, Gain::UNITY, &mut samples);
    samples
}

#[test]
fn hands_out_untouched_bytes_in_packets_of_the_vehicle() {
    let mut pending = Pending::new(vehicle());
    pending.push_untouched(&pattern(0, 5_000));
    assert_eq!(
        pending.take_packet(),
        Some(VehicleSamples::Untouched(pattern(0, 3_840)))
    );
    assert_eq!(pending.take_packet(), None);
    let mut last = pattern(3_840, 1_160);
    last.resize(3_840, 0);
    assert_eq!(pending.take_padded(), Some(VehicleSamples::Untouched(last)));
    assert_eq!(pending.take_padded(), None);
}

#[test]
fn turns_untouched_bytes_into_floats_in_order_once_floats_arrive() {
    let mut pending = Pending::new(vehicle());
    pending.push_untouched(&pattern(0, 1_000));
    pending.extend_floats(Quantize::Exact, |samples| {
        samples.extend_from_slice(&[0.25; 1_420]);
    });
    pending.push_untouched(&pattern(1_000, 1_000));
    let mut expected = floats_of(&pattern(0, 1_000));
    expected.extend_from_slice(&[0.25; 1_420]);
    assert_eq!(
        pending.take_packet(),
        Some(VehicleSamples::Float {
            samples: expected,
            quantize: Quantize::Exact
        })
    );
    let mut rest = floats_of(&pattern(1_000, 1_000));
    rest.resize(1_920, 0.0);
    assert_eq!(
        pending.take_padded(),
        Some(VehicleSamples::Float {
            samples: rest,
            quantize: Quantize::Exact
        })
    );
}

#[test]
fn dithers_every_packet_that_holds_samples_of_a_dithered_path() {
    let mut pending = Pending::new(vehicle());
    pending.push_untouched(&pattern(0, 1_000));
    pending.extend_floats(Quantize::Dither, |samples| {
        samples.extend_from_slice(&[0.25; 2_000]);
    });
    pending.extend_floats(Quantize::Exact, |samples| {
        samples.extend_from_slice(&[0.5; 1_920]);
    });
    let quantize_of = |packet: Option<VehicleSamples>| packet.map(|samples| samples.quantize());
    assert_eq!(quantize_of(pending.take_packet()), Some(Quantize::Dither));
    assert_eq!(quantize_of(pending.take_packet()), Some(Quantize::Dither));
    assert_eq!(quantize_of(pending.take_padded()), Some(Quantize::Dither));
}

#[test]
fn quantizes_as_the_next_path_once_every_dithered_sample_left() {
    let mut pending = Pending::new(vehicle());
    pending.extend_floats(Quantize::Dither, |samples| {
        samples.extend_from_slice(&[0.25; 1_920]);
    });
    let _dithered = pending.take_packet();
    pending.extend_floats(Quantize::Exact, |samples| {
        samples.extend_from_slice(&[0.5; 1_920]);
    });
    assert_eq!(
        pending.take_packet().map(|samples| samples.quantize()),
        Some(Quantize::Exact)
    );
}

#[test]
fn keeps_untouched_bytes_untouched_again_once_every_float_left() {
    let mut pending = Pending::new(vehicle());
    pending.extend_floats(Quantize::Dither, |samples| {
        samples.extend_from_slice(&[0.5; 1_920]);
    });
    assert_eq!(
        pending.take_packet(),
        Some(VehicleSamples::Float {
            samples: vec![0.5; 1_920],
            quantize: Quantize::Dither
        })
    );
    pending.push_untouched(&pattern(0, 3_840));
    assert_eq!(
        pending.take_packet(),
        Some(VehicleSamples::Untouched(pattern(0, 3_840)))
    );
}
