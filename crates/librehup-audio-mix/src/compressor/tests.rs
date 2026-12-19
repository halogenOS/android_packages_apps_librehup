// SPDX-License-Identifier: GPL-3.0-only
use librehup_audio_format::VehicleEncoding;

use super::Compressor;
use crate::settle::Settled;

fn compressor(sample_rate: u32) -> Compressor {
    Compressor::new(sample_rate, Settled::of(VehicleEncoding::Pcm24Packed))
}

fn decibels(gain: f64) -> f64 {
    -20.0 * gain.log10()
}

#[test]
fn leaves_the_background_alone_below_the_knee() {
    let mut compressor = compressor(48_000);
    for _ in 0..48_000 {
        assert_eq!(compressor.gain(0.01).to_bits(), 1.0_f64.to_bits());
    }
    assert!(compressor.at_rest());
}

#[test]
fn lowers_by_five_sixths_of_the_rise_above_the_threshold() {
    let mut compressor = compressor(1_000);
    let mut gain = 0.0;
    for _ in 0..5_000 {
        gain = compressor.gain(1.0);
    }
    assert!((decibels(gain) - 25.0).abs() < 1e-9, "{}", decibels(gain));
}

#[test]
fn bends_softly_within_the_knee() {
    let mut compressor = compressor(1_000);
    let mut gain = 0.0;
    let at_threshold = 10.0_f64.powf(-30.0 / 20.0);
    for _ in 0..5_000 {
        gain = compressor.gain(at_threshold);
    }
    let expected = (5.0 / 6.0) * 9.0 / 12.0;
    assert!(
        (decibels(gain) - expected).abs() < 1e-9,
        "{}",
        decibels(gain)
    );
}

#[test]
fn reaches_the_reduction_within_its_attack_and_lets_go_over_its_release() {
    let mut compressor = compressor(48_000);
    for _ in 0..480 {
        let _attack_runs_for_ten_milliseconds = compressor.gain(1.0);
    }
    let attacked = 25.0 * (1.0 - (-1.0_f64).exp());
    assert!((compressor.reduction_db - attacked).abs() < 1e-6);
    for _ in 0..12_000 {
        let _release_runs_for_250_milliseconds = compressor.gain(0.0);
    }
    assert!((compressor.reduction_db - attacked * (-1.0_f64).exp()).abs() < 1e-6);
}

#[test]
fn comes_to_rest_once_its_gain_no_longer_changes_a_sample() {
    let mut compressor = compressor(48_000);
    for _ in 0..4_800 {
        let _foreground_sounds = compressor.gain(1.0);
    }
    let frames = (0..48_000 * 10)
        .position(|_| {
            let _foreground_ended = compressor.gain(0.0);
            compressor.at_rest()
        })
        .unwrap_or_else(|| panic!("the compressor comes to rest"));
    assert!((4_000 * 48..4_600 * 48).contains(&frames), "{frames}");
}
