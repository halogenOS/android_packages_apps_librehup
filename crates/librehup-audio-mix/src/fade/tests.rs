// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::f64::consts::FRAC_PI_2;
use std::time::Duration;

use librehup_audio_convert::Quantize;
use librehup_audio_format::{VehicleChannels, VehicleEncoding, VehicleFormat, frames_in};

use super::{CROSSFADE, Fade, HOLD_RAMP};
use crate::mixer::{Bus, Mixer, VehicleSamples};

const NONE_FADED_BEFORE: usize = 0;

fn vehicle(sample_rate: u32, channels: VehicleChannels) -> VehicleFormat {
    VehicleFormat::new(sample_rate, VehicleEncoding::Pcm16, channels)
        .unwrap_or_else(|_| panic!("the vehicle plays {sample_rate} Hz"))
}

fn mono() -> VehicleFormat {
    vehicle(48_000, VehicleChannels::Mono)
}

fn stereo() -> VehicleFormat {
    vehicle(48_000, VehicleChannels::Stereo)
}

fn frames(length: Duration, format: VehicleFormat) -> usize {
    usize::try_from(frames_in(length, format.sample_rate()))
        .unwrap_or_else(|_| panic!("a ramp fits in memory"))
}

fn largest_ramp_step(length: Duration, format: VehicleFormat) -> f64 {
    FRAC_PI_2 / f64::from(u32::try_from(frames(length, format)).unwrap_or(u32::MAX)) + 1e-12
}

fn level(value: f64, frames: usize, format: VehicleFormat) -> VehicleSamples {
    VehicleSamples::Float {
        samples: vec![value; frames * format.channels().samples_per_frame()],
        quantize: Quantize::Exact,
    }
}

fn floats(samples: VehicleSamples) -> Vec<f64> {
    match samples {
        VehicleSamples::Float { samples, .. } => samples,
        VehicleSamples::Untouched(_) => panic!("float samples stay float"),
    }
}

fn faded(fade: &mut Fade, value: f64, frames: usize, format: VehicleFormat) -> Vec<f64> {
    let mut samples = level(value, frames, format);
    fade.apply(format, NONE_FADED_BEFORE, &mut samples);
    floats(samples)
}

fn gains(fade: &mut Fade, frames: usize, format: VehicleFormat) -> Vec<f64> {
    faded(fade, 1.0, frames, format)
        .into_iter()
        .step_by(format.channels().samples_per_frame())
        .collect()
}

fn largest_step(before: f64, samples: &[f64]) -> f64 {
    samples
        .iter()
        .fold((before, 0.0_f64), |(previous, largest), sample| {
            (*sample, largest.max((sample - previous).abs()))
        })
        .1
}

fn pcm16(steps: impl IntoIterator<Item = i16>) -> VehicleSamples {
    VehicleSamples::Untouched(steps.into_iter().flat_map(i16::to_le_bytes).collect())
}

fn steps16(bytes: &[u8]) -> Vec<i16> {
    bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|step| i16::from_le_bytes(*step))
        .collect()
}

fn crossing() -> (Fade, Fade) {
    let mut outgoing = Fade::full();
    let mut incoming = Fade::silent();
    outgoing.cross_out();
    incoming.cross_in();
    (outgoing, incoming)
}

#[test]
fn crosses_two_sources_over_250_ms_at_constant_power() {
    let format = mono();
    let (mut outgoing, mut incoming) = crossing();
    let length = frames(CROSSFADE, format);
    let falling = gains(&mut outgoing, length, format);
    let rising = gains(&mut incoming, length, format);
    assert!(
        falling
            .iter()
            .zip(&rising)
            .all(|(falling, rising)| (falling.powi(2) + rising.powi(2) - 1.0).abs() < 1e-12)
    );
    assert!(falling[length - 2] > 0.0 && rising[length - 2] < 1.0);
    assert_eq!(falling[length - 1].to_bits(), 0.0_f64.to_bits());
    assert_eq!(rising[length - 1].to_bits(), 1.0_f64.to_bits());
    assert!(outgoing.is_silent());
    assert!(incoming.is_full());
}

#[test]
fn moves_a_loud_sample_by_no_more_than_the_ramp_allows_from_frame_to_frame() {
    let format = stereo();
    let (mut outgoing, mut incoming) = crossing();
    let length = frames(CROSSFADE, format);
    let bound = 0.9 * largest_ramp_step(CROSSFADE, format);
    assert!(largest_step(0.9, &faded(&mut outgoing, 0.9, length, format)) <= bound);
    assert!(largest_step(0.0, &faded(&mut incoming, 0.9, length, format)) <= bound);
}

#[test]
fn gives_the_same_gains_in_packets_of_any_length() {
    let format = mono();
    let length = frames(CROSSFADE, format);
    let whole = gains(&mut crossing().1, length, format);
    for packet in [1, 7, 480] {
        let mut incoming = crossing().1;
        let pieces: Vec<f64> = (0..length.div_ceil(packet))
            .flat_map(|index| gains(&mut incoming, packet.min(length - index * packet), format))
            .collect();
        assert_eq!(
            pieces.iter().map(|gain| gain.to_bits()).collect::<Vec<_>>(),
            whole.iter().map(|gain| gain.to_bits()).collect::<Vec<_>>(),
            "packets of {packet} frames"
        );
    }
}

#[test]
fn leaves_the_samples_of_a_crossed_in_source_untouched() {
    let format = stereo();
    let mut incoming = crossing().1;
    let _rising = faded(&mut incoming, 0.5, frames(CROSSFADE, format), format);
    let untouched = pcm16([12_345, -32_768, 32_767, 1]);
    let mut samples = untouched.clone();
    incoming.apply(format, NONE_FADED_BEFORE, &mut samples);
    assert_eq!(samples, untouched);
    let exact = level(0.25, 4, format);
    let mut samples = exact.clone();
    incoming.apply(format, NONE_FADED_BEFORE, &mut samples);
    assert_eq!(samples, exact);
}

#[test]
fn rises_from_silence_without_a_step() {
    let format = mono();
    let mut incoming = crossing().1;
    let rising = faded(&mut incoming, 0.8, frames(CROSSFADE, format), format);
    assert!(rising[0] > 0.0 && rising[0] <= 0.8 * largest_ramp_step(CROSSFADE, format));
    assert!(rising.windows(2).all(|pair| pair[0] <= pair[1]));
}

#[test]
fn falls_to_silence_within_5_ms_when_held() {
    let format = stereo();
    let mut held = Fade::full();
    held.hold();
    let falling = faded(&mut held, -0.7, frames(HOLD_RAMP, format), format);
    assert!(largest_step(-0.7, &falling) <= 0.7 * largest_ramp_step(HOLD_RAMP, format));
    assert!(falling.iter().rev().take(2).all(|sample| *sample == 0.0));
    assert!(held.is_silent());
    assert!(
        faded(&mut held, -0.7, 10, format)
            .iter()
            .all(|sample| *sample == 0.0)
    );
}

#[test]
fn rises_from_a_hold_without_a_step() {
    let format = mono();
    let mut held = Fade::full();
    held.hold();
    let _falling = gains(&mut held, frames(HOLD_RAMP, format), format);
    held.release();
    let rising = gains(&mut held, frames(HOLD_RAMP, format), format);
    assert!(largest_step(0.0, &rising) <= largest_ramp_step(HOLD_RAMP, format));
    assert!(held.is_full());
}

#[test]
fn holds_a_crossing_source_without_losing_its_place_in_the_crossfade() {
    let format = mono();
    let mut incoming = crossing().1;
    let quarter = frames(CROSSFADE, format) / 4;
    let _crossing_in = gains(&mut incoming, quarter, format);
    incoming.hold();
    let hold = frames(HOLD_RAMP, format);
    let falling = gains(&mut incoming, hold, format);
    incoming.release();
    let rising = gains(&mut incoming, hold, format);
    assert_eq!(falling[hold - 1].to_bits(), 0.0_f64.to_bits());
    let passed = f64::from(u32::try_from(quarter + 2 * hold).unwrap_or(u32::MAX));
    let crossfade = f64::from(u32::try_from(frames(CROSSFADE, format)).unwrap_or(u32::MAX));
    let expected = (passed / crossfade * FRAC_PI_2).sin();
    assert!(
        (rising[hold - 1] - expected).abs() < 1e-9,
        "{}",
        rising[hold - 1]
    );
}

#[test]
fn turns_back_from_the_gain_it_reached_when_crossed_again() {
    let format = mono();
    let mut incoming = crossing().1;
    let rising = gains(&mut incoming, 100, format);
    incoming.cross_out();
    let falling = gains(&mut incoming, 100, format);
    assert!(largest_step(rising[99], &falling) <= largest_ramp_step(CROSSFADE, format));
    assert!(falling[0] < rising[99]);
    assert!(incoming.is_silent());
}

#[test]
fn never_steps_further_than_one_ramp_step_while_crossed_back_and_forth() {
    let format = mono();
    let mut source = crossing().1;
    let mut previous = 0.0;
    for turn in 0..200 {
        if turn % 2 == 0 {
            source.cross_in();
        } else {
            source.cross_out();
        }
        let packet = gains(&mut source, 37 + turn % 5, format);
        assert!(largest_step(previous, &packet) <= largest_ramp_step(CROSSFADE, format));
        previous = packet[packet.len() - 1];
    }
}

#[test]
fn keeps_its_gain_across_a_switch_of_the_vehicle_format() {
    let before = vehicle(48_000, VehicleChannels::Stereo);
    let after = vehicle(44_100, VehicleChannels::Mono);
    let mut incoming = crossing().1;
    let half = gains(&mut incoming, frames(CROSSFADE, before) / 2, before);
    let rest = gains(&mut incoming, 5_512, after);
    assert!(largest_step(half[half.len() - 1], &rest) <= largest_ramp_step(CROSSFADE, after));
    assert!(!incoming.is_full());
    let last = gains(&mut incoming, 1, after);
    assert_eq!(last[0].to_bits(), 1.0_f64.to_bits());
    assert!(incoming.is_full());
}

#[test]
fn decodes_and_dithers_untouched_samples_while_they_fade() {
    let format = stereo();
    let mut incoming = crossing().1;
    let mut samples = pcm16([16_384, -16_384]);
    incoming.apply(format, NONE_FADED_BEFORE, &mut samples);
    let first_gain = (FRAC_PI_2 / 12_000.0).sin();
    let VehicleSamples::Float { samples, quantize } = samples else {
        panic!("faded samples are float");
    };
    assert_eq!(quantize, Quantize::Dither);
    assert!((samples[0] - 0.5 * first_gain).abs() < 1e-15);
    assert!((samples[1] + 0.5 * first_gain).abs() < 1e-15);
}

#[test]
fn sends_a_crossfade_through_the_mixer_without_a_click() {
    let format = stereo();
    let mut mixer = Mixer::new(format);
    let packet = 960;
    let (mut outgoing, mut incoming) = crossing();
    let mut sent = Vec::new();
    let steady = pcm16(vec![12_000; 2 * packet]);
    sent.extend(steps16(&mixer.mix(&[(&steady, Bus::Foreground)], false)));
    for _ in 0..frames(CROSSFADE, format).div_ceil(packet) {
        let mut leaving = pcm16(vec![12_000; 2 * packet]);
        let mut arriving = pcm16(vec![-12_000; 2 * packet]);
        outgoing.apply(format, NONE_FADED_BEFORE, &mut leaving);
        incoming.apply(format, NONE_FADED_BEFORE, &mut arriving);
        sent.extend(steps16(&mixer.mix(
            &[(&leaving, Bus::Foreground), (&arriving, Bus::Foreground)],
            false,
        )));
    }
    assert!(outgoing.is_silent());
    let mut alone = pcm16(vec![-12_000; 2 * packet]);
    incoming.apply(format, NONE_FADED_BEFORE, &mut alone);
    let after = steps16(&mixer.mix(&[(&alone, Bus::Foreground)], false));
    assert_eq!(after, vec![-12_000; 2 * packet]);
    sent.extend(after);
    let largest = sent
        .iter()
        .step_by(2)
        .map(|left| i32::from(*left))
        .collect::<Vec<_>>()
        .windows(2)
        .map(|pair| (pair[1] - pair[0]).abs())
        .max()
        .unwrap_or(0);
    assert!(largest <= 6, "{largest}");
}

#[test]
fn fades_out_only_while_it_heads_to_silence_and_still_sounds() {
    let format = mono();
    let (mut outgoing, mut incoming) = crossing();
    assert!(outgoing.fades_out());
    assert!(!incoming.fades_out());
    assert!(!Fade::full().fades_out());
    assert!(!Fade::silent().fades_out());
    let length = frames(CROSSFADE, format);
    assert!(gains(&mut outgoing, length - 1, format).last() > Some(&0.0));
    assert!(outgoing.fades_out());
    assert_eq!(gains(&mut outgoing, 1, format), [0.0]);
    assert!(!outgoing.fades_out());
    assert_eq!(gains(&mut incoming, length, format).last(), Some(&1.0));
    incoming.hold();
    assert!(incoming.fades_out());
    assert_eq!(
        gains(&mut incoming, frames(HOLD_RAMP, format), format).last(),
        Some(&0.0)
    );
    assert!(!incoming.fades_out());
    incoming.release();
    assert!(!incoming.fades_out());
}

#[test]
fn keeps_the_frames_that_passed_through_it_before_and_fades_the_rest_from_its_place() {
    let format = stereo();
    let mut reference = crossing().1;
    let mut fade = reference;
    let expected = faded(&mut reference, 1.0, 100, format);
    let passed_before = vec![0.5; 20 * format.channels().samples_per_frame()];
    let mut samples = VehicleSamples::Float {
        samples: [passed_before.clone(), vec![1.0; expected.len()]].concat(),
        quantize: Quantize::Exact,
    };
    fade.apply(format, 20, &mut samples);
    assert_eq!(floats(samples), [passed_before, expected].concat());
}

#[test]
fn rises_from_silence_once_a_hold_cut_short_ends_there() {
    let format = mono();
    let mut held = Fade::full();
    held.hold();
    assert!(gains(&mut held, 10, format).last() > Some(&0.9));
    held.finish_fading_out();
    assert!(held.is_silent());
    held.release();
    let rising = gains(&mut held, frames(HOLD_RAMP, format), format);
    assert!(largest_step(0.0, &rising) <= largest_ramp_step(HOLD_RAMP, format));
    assert!(held.is_full());
}

#[test]
fn crosses_back_in_from_silence_once_a_crossfade_cut_short_ends_there() {
    let format = mono();
    let mut outgoing = crossing().0;
    let quarter = frames(CROSSFADE, format) / 4;
    assert!(gains(&mut outgoing, quarter, format).last() > Some(&0.9));
    outgoing.finish_fading_out();
    assert!(outgoing.is_silent());
    outgoing.cross_in();
    let rising = gains(&mut outgoing, frames(CROSSFADE, format), format);
    assert!(largest_step(0.0, &rising) <= largest_ramp_step(CROSSFADE, format));
    assert!(outgoing.is_full());
}

#[test]
fn keeps_a_fade_in_going_when_told_to_finish_fading_out() {
    let format = mono();
    let mut incoming = crossing().1;
    let first = gains(&mut incoming, 10, format);
    incoming.finish_fading_out();
    let next = gains(&mut incoming, 1, format);
    assert!(!incoming.is_silent());
    assert!(next[0] > first[first.len() - 1]);
}
