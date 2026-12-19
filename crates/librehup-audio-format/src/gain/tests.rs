// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use crate::{Gain, GainOutOfRange};

fn gain(left: f32, right: f32) -> Gain {
    Gain::new(left, right).unwrap_or_else(|_| panic!("{left} and {right} are gains"))
}

#[test]
fn stereo_channels_take_their_side_and_further_channels_the_mean() {
    let balanced_left = gain(1.0, 0.5);
    assert_eq!(balanced_left.of_channel(0, 6), Gain::UNIT);
    assert_eq!(balanced_left.of_channel(1, 6), Gain::UNIT / 2);
    assert_eq!(balanced_left.of_channel(2, 6), Gain::UNIT * 3 / 4);
}

#[test]
fn a_single_channel_takes_the_mean_of_both_sides() {
    assert_eq!(gain(0.0, 0.5).of_channel(0, 1), Gain::UNIT / 4);
}

#[test]
fn the_factor_of_a_channel_is_its_share_of_the_unit() {
    assert_eq!(
        gain(1.0, 0.25).factor_of_channel(1, 2).to_bits(),
        0.25_f64.to_bits()
    );
    assert_eq!(
        Gain::UNITY.factor_of_channel(0, 1).to_bits(),
        1.0_f64.to_bits()
    );
}

#[test]
fn unity_is_full_scale() {
    assert_eq!(gain(1.0, 1.0), Gain::UNITY);
}

#[test]
fn a_gain_outside_zero_to_one_is_refused() {
    for refused in [-0.25, 1.5, f32::NAN, f32::INFINITY] {
        assert_eq!(Gain::new(refused, 1.0), Err(GainOutOfRange));
    }
}
