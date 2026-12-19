// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::f64::consts::{PI, SQRT_2};

const SERIES_LIMIT: f64 = 2.5;
const FRACTION_DEPTH: u16 = 60;
const SERIES_PRECISION: f64 = 1e-17;

pub(crate) fn density(x: f64) -> f64 {
    (-0.5 * x * x).exp() / (2.0 * PI).sqrt()
}

pub(crate) fn cumulative(x: f64) -> f64 {
    0.5 * complementary_error(-x / SQRT_2)
}

pub(crate) fn probability_within(bound: f64) -> f64 {
    let x = bound / SQRT_2;
    if x < SERIES_LIMIT {
        error_series(x)
    } else {
        1.0 - complementary_error(x)
    }
}

fn complementary_error(x: f64) -> f64 {
    if x < 0.0 {
        2.0 - complementary_error(-x)
    } else if x < SERIES_LIMIT {
        1.0 - error_series(x)
    } else {
        (-x * x).exp() / PI.sqrt() / continued_fraction(x)
    }
}

fn error_series(x: f64) -> f64 {
    let mut power = x;
    let mut sum = x;
    let mut order = 0.0;
    while power.abs() > SERIES_PRECISION * sum.abs() {
        order += 1.0;
        power *= -x * x / order;
        sum += power / (2.0 * order + 1.0);
    }
    2.0 / PI.sqrt() * sum
}

fn continued_fraction(x: f64) -> f64 {
    (1..=FRACTION_DEPTH)
        .rev()
        .fold(x, |tail, order| x + f64::from(order) / 2.0 / tail)
}

#[cfg(test)]
mod tests;
