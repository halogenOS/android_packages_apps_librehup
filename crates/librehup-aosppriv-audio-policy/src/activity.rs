// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_hosted_audio::{CaptureActivity, PcmFormat, duration_of};

#[cfg(test)]
mod tests;

const REMOTE_SUBMIX_PIPE_FRAMES: u64 = 4096;
const REMOTE_SUBMIX_PIPE_RATE: u32 = 48_000;

#[must_use]
pub fn rerouted_activity(format: PcmFormat) -> CaptureActivity {
    CaptureActivity::Reported {
        tail: duration_of(REMOTE_SUBMIX_PIPE_FRAMES, REMOTE_SUBMIX_PIPE_RATE)
            + duration_of(format.packet_frames(), format.sample_rate()),
    }
}
