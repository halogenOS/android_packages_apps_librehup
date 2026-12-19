// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use super::{cumulative, density};

#[test]
fn the_cumulative_matches_reference_values_relative_to_their_size_into_the_far_tail() {
    let references = [
        (0.0, 0.5),
        (1.0, 0.841_344_746_068_542_9),
        (1.96, 0.975_002_104_851_779_5),
        (-1.96, 0.024_997_895_148_220_435),
        (-3.0, 0.001_349_898_031_630_095_7),
        (-3.5, 0.000_232_629_079_035_525_04),
        (-3.6, 0.000_159_108_590_157_534),
        (-5.0, 2.866_515_718_791_945_5e-7),
        (-8.0, 6.220_960_574_271_82e-16),
        (-12.0, 1.776_482_112_077_702e-33),
        (-30.0, 4.906_713_927_148_764e-198),
    ];
    for (x, expected) in references {
        let error = (cumulative(x) - expected).abs() / expected;
        assert!(error < 1e-10, "at {x} the relative error is {error}");
    }
}

#[test]
fn the_two_tails_add_up_to_one() {
    for x in [0.3, 1.7, 3.2, 3.6, 6.0] {
        assert!(
            (cumulative(x) + cumulative(-x) - 1.0).abs() < 1e-15,
            "at {x}"
        );
    }
}

#[test]
fn the_density_is_the_slope_of_the_cumulative() {
    let step = 1e-5;
    for x in [-4.0, -1.0, 0.0, 0.5, 2.5] {
        let slope = (cumulative(x + step) - cumulative(x - step)) / (2.0 * step);
        assert!((density(x) - slope).abs() < 1e-9, "at {x}");
    }
}
