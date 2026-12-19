// SPDX-License-Identifier: GPL-3.0-only
use std::f64::consts::FRAC_1_SQRT_2;

use librehup_audio_format::{ChannelLayout, ChannelPosition, VehicleChannels};

use super::Mix;
use crate::test_signals::{layout, stereo};

const ROUNDING: f64 = 1e-12;

fn mixed(from: ChannelLayout, to: VehicleChannels, input: &[f64]) -> Vec<f64> {
    let mut output = Vec::new();
    Mix::new(from, to).apply(input, &mut output);
    output
}

fn assert_close(actual: &[f64], expected: &[f64]) {
    assert_eq!(actual.len(), expected.len());
    for (actual, expected) in actual.iter().zip(expected) {
        assert!(
            (actual - expected).abs() < ROUNDING,
            "{actual} is not {expected}"
        );
    }
}

#[test]
fn keeps_stereo_as_it_is() {
    let frames = [0.1, -0.2, 0.3, 0.4];
    assert_eq!(mixed(stereo(), VehicleChannels::Stereo, &frames), frames);
}

#[test]
fn plays_one_channel_on_both_sides_at_its_level() {
    for position in ChannelPosition::ALL {
        let from = ChannelLayout::new([position]);
        assert_eq!(
            mixed(from, VehicleChannels::Stereo, &[0.5, -0.25]),
            [0.5, 0.5, -0.25, -0.25]
        );
        assert_eq!(
            mixed(from, VehicleChannels::Mono, &[0.5, -0.25]),
            [0.5, -0.25]
        );
    }
}

#[test]
fn averages_the_sides_for_one_channel_of_the_vehicle() {
    assert_close(
        &mixed(stereo(), VehicleChannels::Mono, &[0.5, -0.25, 1.0, 1.0]),
        &[0.125, 1.0],
    );
}

#[test]
fn folds_surround_into_stereo_with_the_levels_of_the_recommendation() {
    let loudest = 1.0 + 2.0 * FRAC_1_SQRT_2;
    let centre = FRAC_1_SQRT_2 / loudest;
    let expected = [
        [1.0 / loudest, 0.0],
        [0.0, 1.0 / loudest],
        [centre, centre],
        [0.0, 0.0],
        [centre, 0.0],
        [0.0, centre],
    ];
    for (channel, expected) in expected.iter().enumerate() {
        let mut frame = [0.0; 6];
        frame[channel] = 1.0;
        assert_close(&mixed(layout(6), VehicleChannels::Stereo, &frame), expected);
    }
}

#[test]
fn never_goes_past_full_scale_when_every_channel_is_at_it() {
    for count in 1..=8 {
        let frame = vec![1.0; count];
        for vehicle in [VehicleChannels::Stereo, VehicleChannels::Mono] {
            let output = mixed(layout(count), vehicle, &frame);
            assert!(
                output.iter().all(|sample| *sample <= 1.0 + ROUNDING),
                "{count}"
            );
        }
    }
}

#[test]
fn makes_a_frame_for_each_channel_of_the_vehicle() {
    for count in 1..=8 {
        let input = vec![0.5; 3 * count];
        assert_eq!(
            mixed(layout(count), VehicleChannels::Stereo, &input).len(),
            6
        );
        assert_eq!(mixed(layout(count), VehicleChannels::Mono, &input).len(), 3);
    }
}
