// SPDX-License-Identifier: GPL-3.0-only
use librehup_audio_convert::Quantize;
use librehup_audio_format::{VehicleChannels, VehicleEncoding, VehicleFormat};

use super::{Bus, Mixer, VehicleSamples};

fn vehicle(encoding: VehicleEncoding) -> VehicleFormat {
    VehicleFormat::new(48_000, encoding, VehicleChannels::Stereo)
        .unwrap_or_else(|_| panic!("the vehicle plays"))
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

fn floats(samples: Vec<f64>, quantize: Quantize) -> VehicleSamples {
    VehicleSamples::Float { samples, quantize }
}

fn within_one_step(sent: &[i16], expected: &[i16]) -> bool {
    sent.len() == expected.len()
        && sent
            .iter()
            .zip(expected)
            .all(|(sent, expected)| (i32::from(*sent) - i32::from(*expected)).abs() <= 1)
}

fn level(steps: i16, frames: usize) -> VehicleSamples {
    pcm16(std::iter::repeat_n(steps, 2 * frames))
}

#[test]
fn adds_two_quiet_streams_within_the_dither_of_one_step() {
    let mut mixer = Mixer::new(vehicle(VehicleEncoding::Pcm16));
    let foreground = pcm16([100, -200, 300, 400]);
    let background = pcm16([7, 8, -9, 10]);
    let sent = mixer.mix(
        &[
            (&foreground, Bus::Foreground),
            (&background, Bus::Background),
        ],
        false,
    );
    assert!(within_one_step(&steps16(&sent), &[107, -192, 291, 410]));
    assert!(mixer.at_rest());
}

#[test]
fn lowers_the_background_under_a_loud_foreground() {
    let mut mixer = Mixer::new(vehicle(VehicleEncoding::Pcm16));
    let foreground = floats(vec![0.5; 2 * 4_800], Quantize::Exact);
    let background = floats(vec![0.25; 2 * 4_800], Quantize::Exact);
    let mut sent = Vec::new();
    for _ in 0..10 {
        sent = mixer.mix(
            &[
                (&foreground, Bus::Foreground),
                (&background, Bus::Background),
            ],
            false,
        );
    }
    let lowered = 0.25 * 10.0_f64.powf(-(5.0 / 6.0) * (20.0 * 0.5_f64.log10() + 30.0) / 20.0);
    let expected = (0.5 + lowered) * 32_768.0;
    let last = f64::from(steps16(&sent)[2 * 4_800 - 1]);
    assert!((last - expected).abs() <= 1.5, "{last} is not {expected}");
}

#[test]
fn keeps_a_loud_sum_of_two_streams_within_full_scale() {
    let mut mixer = Mixer::new(vehicle(VehicleEncoding::Pcm24Packed));
    let speech = floats(vec![0.9; 2 * 960], Quantize::Dither);
    let prompt = floats([-0.9, 0.95].repeat(960), Quantize::Dither);
    let sent = mixer.mix(
        &[(&speech, Bus::Foreground), (&prompt, Bus::Foreground)],
        false,
    );
    let highest = 8_388_608.0 * 0.9999 + 1.0;
    let steps: Vec<f64> = sent
        .as_chunks::<3>()
        .0
        .iter()
        .map(|[a, b, c]| f64::from(i32::from_le_bytes([0, *a, *b, *c]) >> 8))
        .collect();
    assert!(steps.iter().all(|step| step.abs() <= highest));
    assert!(
        steps
            .iter()
            .skip(1)
            .step_by(2)
            .all(|step| *step > 8_000_000.0)
    );
}

#[test]
fn ducks_a_lone_stream_for_the_vehicle() {
    let mut mixer = Mixer::new(vehicle(VehicleEncoding::Pcm16));
    let sent = mixer.mix(&[(&level(10_000, 24_000), Bus::Background)], true);
    let steps = steps16(&sent);
    assert!((i32::from(steps[2 * 24_000 - 1]) - 2_000).abs() <= 1);
    assert!(!mixer.at_rest());
}

#[test]
fn comes_to_rest_once_the_background_is_back_at_full_level() {
    let mut mixer = Mixer::new(vehicle(VehicleEncoding::Pcm16));
    let voice = level(16_000, 960);
    let music = level(4_000, 960);
    for _ in 0..10 {
        let _both_sound = mixer.mix(
            &[(&voice, Bus::Foreground), (&music, Bus::Background)],
            false,
        );
    }
    let slots = (0..1_000)
        .position(|_| {
            let _music_alone = mixer.mix(&[(&music, Bus::Background)], false);
            mixer.at_rest()
        })
        .unwrap_or_else(|| panic!("the mixer comes to rest"));
    assert!((130..160).contains(&slots), "{slots}");
}

#[test]
fn rests_and_writes_the_foreground_exactly_as_soon_as_the_background_stops() {
    let mut mixer = Mixer::new(vehicle(VehicleEncoding::Pcm16));
    let voice = level(16_000, 960);
    let music = level(4_000, 960);
    let _both_sound = mixer.mix(
        &[(&voice, Bus::Foreground), (&music, Bus::Background)],
        false,
    );
    assert!(!mixer.at_rest());
    let voice_alone = mixer.mix(&[(&voice, Bus::Foreground)], false);
    assert!(mixer.at_rest());
    assert_eq!(steps16(&voice_alone), [16_000; 2 * 960]);
}

#[test]
fn writes_a_lone_exact_stream_as_its_steps() {
    let mut mixer = Mixer::new(vehicle(VehicleEncoding::Pcm16));
    let exact = floats(vec![0.5, -0.25, 0.0, 1.0 / 32_768.0], Quantize::Exact);
    assert_eq!(
        steps16(&mixer.mix(&[(&exact, Bus::Background)], false)),
        [16_384, -8_192, 0, 1]
    );
}

#[test]
fn dithers_a_lone_stream_of_a_dithered_path_also_where_it_falls_silent() {
    let mut mixer = Mixer::new(vehicle(VehicleEncoding::Pcm16));
    let between = floats(vec![100.3 / 32_768.0; 2_000], Quantize::Dither);
    let steps = steps16(&mixer.mix(&[(&between, Bus::Background)], false));
    assert!(steps.iter().all(|step| (99..=101).contains(step)));
    let silent = floats(vec![0.0; 2_000], Quantize::Dither);
    let steps = steps16(&mixer.mix(&[(&silent, Bus::Background)], false));
    assert!(steps.iter().all(|step| (-1..=1).contains(step)));
    assert!(steps.iter().any(|step| *step != 0));
}

#[test]
fn dithers_a_mix_of_exact_streams() {
    let mut mixer = Mixer::new(vehicle(VehicleEncoding::Pcm16));
    let untouched = level(1_000, 1_000);
    let exact = floats(vec![1_000.0 / 32_768.0; 2_000], Quantize::Exact);
    let steps = steps16(&mixer.mix(
        &[(&untouched, Bus::Foreground), (&exact, Bus::Foreground)],
        false,
    ));
    assert!(steps.iter().all(|step| (1_999..=2_001).contains(step)));
    assert!(steps.iter().any(|step| *step != 2_000));
}

#[test]
fn dithers_a_lone_exact_stream_while_the_duck_moves() {
    let mut mixer = Mixer::new(vehicle(VehicleEncoding::Pcm16));
    let _ducked = mixer.mix(&[(&level(10_000, 960), Bus::Background)], true);
    let silent = floats(vec![0.0; 2 * 100], Quantize::Exact);
    let steps = steps16(&mixer.mix(&[(&silent, Bus::Background)], false));
    assert!(!mixer.at_rest());
    assert!(steps.iter().any(|step| *step != 0));
}

#[test]
fn mixes_untouched_and_converted_samples_alike() {
    let mut mixer = Mixer::new(vehicle(VehicleEncoding::Pcm16));
    let untouched = pcm16([1_000, 2_000]);
    let converted = floats(
        vec![1_000.0 / 32_768.0, 2_000.0 / 32_768.0],
        Quantize::Exact,
    );
    let sent = mixer.mix(
        &[(&untouched, Bus::Foreground), (&converted, Bus::Foreground)],
        false,
    );
    assert!(within_one_step(&steps16(&sent), &[2_000, 4_000]));
}

#[test]
fn mixes_nothing_into_nothing() {
    let mut mixer = Mixer::new(vehicle(VehicleEncoding::Pcm16));
    assert_eq!(mixer.mix(&[], false), Vec::<u8>::new());
}
