// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use librehup_hosted_audio::{CaptureActivity, PcmFormat, SampleEncoding, VehicleChannels};

use super::rerouted_activity;

#[test]
fn the_tail_covers_the_remote_submix_pipe_and_one_read() {
    let format = PcmFormat::fixed::<48_000>(SampleEncoding::Pcm16, VehicleChannels::Stereo);
    assert_eq!(
        rerouted_activity(format),
        CaptureActivity::Reported {
            tail: Duration::from_nanos(85_333_333) + Duration::from_millis(20)
        }
    );
}
