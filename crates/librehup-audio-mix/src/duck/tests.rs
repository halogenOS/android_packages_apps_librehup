// SPDX-License-Identifier: GPL-3.0-only
use super::{DUCKED_GAIN, Duck};

#[test]
fn lowers_to_a_fifth_over_half_a_second_and_holds_there() {
    let mut duck = Duck::new(1_000);
    let mut samples = vec![1.0; 1_000];
    duck.apply(true, &mut samples, 1);
    assert!((samples[249] - 0.6).abs() < 1e-9, "{}", samples[249]);
    assert!((samples[499] - DUCKED_GAIN).abs() < 1e-9);
    assert!(
        samples[500..]
            .iter()
            .all(|sample| (sample - DUCKED_GAIN).abs() < 1e-9)
    );
}

#[test]
fn rises_back_to_exactly_full_level() {
    let mut duck = Duck::new(1_000);
    duck.apply(true, &mut vec![1.0; 600], 1);
    let mut samples = vec![1.0; 600];
    duck.apply(false, &mut samples, 1);
    assert!(duck.at_rest());
    assert_eq!(samples[599].to_bits(), 1.0_f64.to_bits());
}

#[test]
fn changes_nothing_while_not_ducked() {
    let mut duck = Duck::new(48_000);
    let mut samples = vec![0.3, -0.7];
    duck.apply(false, &mut samples, 2);
    assert_eq!(samples, [0.3, -0.7]);
}
