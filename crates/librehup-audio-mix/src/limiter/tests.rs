// SPDX-License-Identifier: GPL-3.0-only
use librehup_audio_format::VehicleEncoding;

use super::{CEILING, Limiter};
use crate::settle::Settled;

fn limiter() -> Limiter {
    Limiter::new(48_000, Settled::of(VehicleEncoding::Pcm16))
}

#[test]
fn passes_samples_below_the_ceiling_untouched() {
    let mut limiter = limiter();
    let input: Vec<f64> = (0..960)
        .map(|frame| f64::from(frame % 7) / 8.0 - 0.4)
        .collect();
    let mut samples = input.clone();
    limiter.limit(&mut samples, 2);
    assert_eq!(samples, input);
    assert!(limiter.at_rest());
}

#[test]
fn keeps_every_frame_under_the_ceiling_from_its_first_sample() {
    let mut limiter = limiter();
    let mut samples = vec![0.5, -0.5, 1.8, -0.2, 1.2, 1.9, -2.5, 0.1];
    limiter.limit(&mut samples, 2);
    assert!(
        samples.iter().all(|sample| sample.abs() <= CEILING + 1e-12),
        "{samples:?}"
    );
}

#[test]
fn lowers_both_channels_of_a_frame_alike() {
    let mut limiter = limiter();
    let mut samples = vec![1.6, 0.4];
    limiter.limit(&mut samples, 2);
    assert!((samples[0] / samples[1] - 4.0).abs() < 1e-12);
}

#[test]
fn rises_again_over_its_release_and_comes_to_rest() {
    let mut limiter = limiter();
    limiter.limit(&mut [2.0], 1);
    let mut quiet = vec![0.1; 4_800];
    limiter.limit(&mut quiet, 1);
    let released = 1.0 - (1.0 - CEILING / 2.0) * (-1.0_f64).exp();
    let Some(gain) = limiter.lowered else {
        panic!("the limiter still lowers after one release time");
    };
    assert!((gain - released).abs() < 1e-4, "{gain}");
    limiter.limit(&mut vec![0.1; 48_000], 1);
    assert!(limiter.at_rest());
}
