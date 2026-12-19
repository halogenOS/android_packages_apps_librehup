// SPDX-License-Identifier: GPL-3.0-only
use super::{Kernel, Phase, Phases, cutoff, radius, weight};

const ROUNDING: f64 = 1e-14;

fn kernel(from: u32, to: u32) -> Kernel {
    Kernel::new(from, to)
        .unwrap_or_else(|_| panic!("the filter from {from} to {to} Hz fits the machine"))
}

fn direct_weights(from: u32, to: u32, fraction: f64) -> Vec<f64> {
    let Ok(radius) = radius(from, to) else {
        panic!("the radius from {from} to {to} Hz fits 32 bits");
    };
    let weights: Vec<f64> = (0..=2 * radius)
        .map(|tap| {
            weight(
                f64::from(tap) - f64::from(radius) - fraction,
                cutoff(from, to),
                radius,
            )
        })
        .collect();
    let sum: f64 = weights.iter().sum();
    weights.into_iter().map(|weight| weight / sum).collect()
}

fn phases(kernel: &Kernel, count: u32) -> impl Iterator<Item = (u32, Phase)> + '_ {
    (0..count).scan(Phase::START, |phase, output| {
        let current = *phase;
        *phase = kernel.next(current).phase;
        Some((output, current))
    })
}

fn fraction_of_output(from: u32, to: u32, output: u32) -> f64 {
    let numerator = u64::from(output) * u64::from(from) % u64::from(to);
    let Ok(numerator) = u32::try_from(numerator) else {
        panic!("{numerator} lies below {to}");
    };
    f64::from(numerator) / f64::from(to)
}

fn largest_difference(a: &[f64], b: &[f64]) -> f64 {
    assert_eq!(a.len(), b.len());
    a.iter()
        .zip(b)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0, f64::max)
}

#[test]
fn widens_the_filter_by_the_ratio_of_a_slower_output() {
    assert_eq!(radius(44_100, 48_000), Ok(128));
    assert_eq!(radius(48_000, 44_100), Ok(140));
    assert_eq!(radius(96_000, 48_000), Ok(256));
    assert_eq!(radius(192_000, 8_000), Ok(3_072));
}

#[test]
fn holds_every_position_that_the_frames_of_common_rates_fall_on() {
    for (from, to, count) in [
        (44_100, 48_000, 160),
        (48_000, 44_100, 147),
        (44_100, 88_200, 2),
        (96_000, 88_200, 147),
        (24_000, 44_100, 147),
        (11_025, 48_000, 640),
        (192_000, 44_100, 147),
    ] {
        assert_eq!(
            Phases::new(from, to),
            Ok(Phases::Exact { count }),
            "{from} to {to}"
        );
    }
}

#[test]
fn interpolates_between_positions_for_rates_without_a_common_grid() {
    assert_eq!(
        Phases::new(44_101, 48_000),
        Ok(Phases::Interpolated { count: 1_024 })
    );
    assert_eq!(
        Phases::new(192_000, 8_001),
        Ok(Phases::Interpolated { count: 43 })
    );
}

#[test]
fn moves_each_output_frame_by_the_ratio_of_the_rates_without_drifting() {
    for (from, to) in [(44_100, 48_000), (192_000, 8_000), (8_000, 8_001)] {
        let kernel = kernel(from, to);
        let mut phase = Phase::START;
        let mut passed = 0_u64;
        for _ in 0..to {
            let next = kernel.next(phase);
            phase = next.phase;
            passed += u64::try_from(next.frames_passed).unwrap_or_else(|_| panic!("a count"));
        }
        assert_eq!(phase, Phase::START, "{from} to {to}");
        assert_eq!(passed, u64::from(from), "{from} to {to}");
    }
}

#[test]
fn the_weights_of_a_held_position_are_the_weights_of_the_filter_there() {
    let kernel = kernel(44_100, 48_000);
    let mut weights = Vec::new();
    for (output, phase) in phases(&kernel, 320) {
        kernel.weights(phase, &mut weights);
        let direct = direct_weights(44_100, 48_000, fraction_of_output(44_100, 48_000, output));
        assert!(largest_difference(&weights, &direct) < ROUNDING, "{output}");
    }
}

const INTERPOLATION_ERROR: f64 = 1.0 / 8_589_934_592.0;

#[test]
fn interpolated_weights_follow_the_filter_between_its_positions() {
    for (from, to) in [(44_101, 48_000), (192_000, 8_001), (8_000, 47_999)] {
        let kernel = kernel(from, to);
        let mut weights = Vec::new();
        for (output, phase) in phases(&kernel, 40) {
            kernel.weights(phase, &mut weights);
            let direct = direct_weights(from, to, fraction_of_output(from, to, output));
            assert!(
                largest_difference(&weights, &direct) < INTERPOLATION_ERROR,
                "{from} to {to} at output {output}: {}",
                largest_difference(&weights, &direct)
            );
        }
    }
}

#[test]
fn the_weights_of_every_position_add_up_to_one() {
    for (from, to) in [(44_100, 48_000), (96_000, 44_100), (44_101, 48_000)] {
        let kernel = kernel(from, to);
        let mut weights = Vec::new();
        for (_, phase) in phases(&kernel, 200) {
            kernel.weights(phase, &mut weights);
            assert!((weights.iter().sum::<f64>() - 1.0).abs() < ROUNDING);
        }
    }
}
