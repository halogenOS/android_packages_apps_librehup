// SPDX-License-Identifier: GPL-3.0-only
use super::Resampling;
use crate::test_signals::{fit, frames_at, index, sine, without_filter_fades};

const STEP_24_BIT: f64 = 1.0 / 8_388_608.0;

const FLAT: f64 = 0.999_884_9;

fn resampled(from: u32, to: u32, input: &[f64]) -> Vec<f64> {
    let mut resampling = resampling(from, to, 1);
    let mut output = Vec::new();
    resampling.push(input, &mut output);
    resampling.finish(&mut output);
    output
}

fn resampling(from: u32, to: u32, channels: usize) -> Resampling {
    Resampling::new(from, to, channels)
        .unwrap_or_else(|_| panic!("the resampler from {from} to {to} Hz fits the machine"))
}

fn inside(output: &[f64], rate: u32) -> &[f64] {
    without_filter_fades(output, rate, 1)
}

#[test]
fn holds_what_the_input_comes_to_at_the_rate_of_the_output() {
    for (from, to) in [
        (44_100, 48_000),
        (96_000, 48_000),
        (8_000, 48_000),
        (192_000, 8_000),
        (11_025, 44_100),
        (44_101, 48_000),
    ] {
        let packet = index(from / 50);
        let mut resampling = resampling(from, to, 1);
        for frames in [0, 1, 2, 3, packet - 1, packet, 3 * packet + 7] {
            let mut output = Vec::new();
            resampling.push(&vec![0.25; frames], &mut output);
            resampling.finish(&mut output);
            assert_eq!(output.len(), frames_at(from, to, frames), "{from} to {to}");
        }
    }
}

#[test]
fn keeps_the_frequency_and_the_level_of_a_sine() {
    for (from, to) in [
        (44_100, 48_000),
        (48_000, 44_100),
        (96_000, 88_200),
        (8_000, 48_000),
        (192_000, 44_100),
        (44_101, 48_000),
    ] {
        let output = resampled(from, to, &sine(from, 997.0, 0.5, from / 10));
        let fitted = fit(inside(&output, to), to, 997.0);
        assert!(
            (fitted.amplitude - 0.5).abs() < STEP_24_BIT,
            "{from} to {to}"
        );
        assert!(fitted.remainder < STEP_24_BIT, "{from} to {to}");
    }
}

#[test]
fn passes_the_band_up_to_twenty_kilohertz_flat_without_images() {
    for (from, to) in [(44_100, 48_000), (48_000, 44_100), (44_100, 88_200)] {
        let output = resampled(from, to, &sine(from, 20_000.0, 0.5, from / 10));
        let fitted = fit(inside(&output, to), to, 20_000.0);
        assert!(fitted.amplitude > 0.5 * FLAT, "{from} to {to}");
        assert!(fitted.amplitude <= 0.5 / FLAT, "{from} to {to}");
        assert!(
            fitted.remainder < STEP_24_BIT / 4.0,
            "{from} to {to}: {}",
            fitted.remainder
        );
    }
}

#[test]
fn removes_what_the_output_rate_cannot_hold() {
    let output = resampled(96_000, 44_100, &sine(96_000, 30_000.0, 0.5, 9_600));
    let output = inside(&output, 44_100);
    assert!(fit(output, 44_100, 14_100.0).amplitude < STEP_24_BIT);
    assert!(output.iter().all(|sample| sample.abs() < STEP_24_BIT));
}

#[test]
fn keeps_a_constant_level_exactly() {
    let output = resampled(44_100, 48_000, &vec![0.25; 4_410]);
    assert!(
        inside(&output, 48_000)
            .iter()
            .all(|sample| (sample - 0.25).abs() < 1e-14)
    );
}

#[test]
fn starts_where_the_input_starts() {
    let mut input = vec![0.0; 4_410];
    input[1_000] = 1.0;
    let output = resampled(44_100, 48_000, &input);
    let (peak, _) = output
        .iter()
        .enumerate()
        .max_by(|(_, a), (_, b)| a.abs().total_cmp(&b.abs()))
        .unwrap_or_else(|| panic!("the output holds frames"));
    assert_eq!(peak, 1_000 * 48_000 / 44_100);
}

#[test]
fn gives_the_same_frames_however_the_input_is_split() {
    let input = sine(44_100, 440.0, 0.5, 4_410);
    let whole = resampled(44_100, 48_000, &input);
    let mut resampling = resampling(44_100, 48_000, 1);
    let mut split = Vec::new();
    for part in input.chunks(97) {
        resampling.push(part, &mut split);
    }
    resampling.finish(&mut split);
    assert_eq!(split, whole);
}

#[test]
fn starts_afresh_after_finishing() {
    let input = sine(44_100, 440.0, 0.5, 2_000);
    let mut resampling = resampling(44_100, 48_000, 1);
    let mut first = Vec::new();
    resampling.push(&input, &mut first);
    resampling.finish(&mut first);
    let mut second = Vec::new();
    resampling.push(&input, &mut second);
    resampling.finish(&mut second);
    assert_eq!(second, first);
}

#[test]
fn keeps_the_channels_apart() {
    let mono = sine(44_100, 440.0, 0.5, 22_050);
    let frames: Vec<f64> = mono.iter().flat_map(|sample| [*sample, 0.0]).collect();
    let mut resampling = resampling(44_100, 48_000, 2);
    let mut output = Vec::new();
    resampling.push(&frames, &mut output);
    resampling.finish(&mut output);
    let left: Vec<f64> = output.iter().step_by(2).copied().collect();
    let right: Vec<f64> = output.iter().skip(1).step_by(2).copied().collect();
    assert!(right.iter().all(|sample| *sample == 0.0));
    assert!((fit(inside(&left, 48_000), 48_000, 440.0).amplitude - 0.5).abs() < STEP_24_BIT);
}

#[test]
fn passes_a_stream_at_the_rate_of_the_vehicle_unchanged() {
    let input = sine(48_000, 440.0, 0.5, 960);
    assert_eq!(resampled(48_000, 48_000, &input), input);
}

#[test]
fn holds_no_more_frames_than_its_filter_needs_while_running() {
    let input = vec![0.1; 882];
    let mut resampling = resampling(44_100, 48_000, 2);
    let mut output = Vec::new();
    for _ in 0..20 {
        resampling.push(&input, &mut output);
    }
    let Resampling::Resampled(resampler) = &resampling else {
        panic!("the rates differ");
    };
    assert!(resampler.frames.len() <= (2 * resampler.kernel.radius() + 1 + 441) * 2);
}
