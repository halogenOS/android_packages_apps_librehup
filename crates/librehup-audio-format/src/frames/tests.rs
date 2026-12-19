// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use crate::{duration_of, frames_in};

#[test]
fn counts_the_whole_frames_of_a_duration_and_back() {
    assert_eq!(frames_in(Duration::from_millis(20), 11_025), 220);
    assert_eq!(duration_of(441, 44_100), Duration::from_millis(10));
    assert_eq!(duration_of(1, 3), Duration::from_nanos(333_333_333));
}
