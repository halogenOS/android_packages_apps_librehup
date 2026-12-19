// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

pub(crate) struct KeyFrames {
    interval: Duration,
    newest: Option<Duration>,
}

impl KeyFrames {
    pub(crate) const fn new(interval: Duration) -> Self {
        Self {
            interval,
            newest: None,
        }
    }

    pub(crate) fn request_after(&mut self, timestamp: Duration, key_frame: bool) -> bool {
        let overdue = !key_frame
            && self
                .newest
                .is_some_and(|newest| timestamp.saturating_sub(newest) >= self.interval);
        if key_frame || overdue {
            self.newest = Some(timestamp);
        }
        overdue
    }
}
