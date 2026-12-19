// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

#[cfg(test)]
mod tests;

pub(crate) fn share_kept_per_frame(time_constant: Duration, sample_rate: u32) -> f64 {
    (-1.0 / (time_constant.as_secs_f64() * f64::from(sample_rate))).exp()
}
