// SPDX-License-Identifier: GPL-3.0-only
use std::f64::consts::E;
use std::time::Duration;

use super::share_kept_per_frame;

#[test]
fn keeps_one_e_th_of_a_value_after_the_frames_of_its_time_constant() {
    for (time_constant, sample_rate, frames) in [
        (Duration::from_millis(10), 48_000, 480),
        (Duration::from_millis(250), 44_100, 11_025),
    ] {
        let kept = share_kept_per_frame(time_constant, sample_rate).powi(frames);
        assert!((kept - E.recip()).abs() < 1e-12, "{kept}");
    }
}
